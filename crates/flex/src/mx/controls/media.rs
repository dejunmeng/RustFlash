//! mx.controls.SWFLoader / mx.controls.VideoDisplay：媒体加载控件。
//!
//! 对齐 Flex SDK 的公开行为（无真实 SWF/FLV 解码，仅状态机 + 可视化占位）：
//!
//! `SWFLoader`（`frameworks/projects/framework/src/mx/controls/SWFLoader.as`）：
//! - `source`、`autoLoad`（默认 true）、`scaleContent`（默认 true）、
//!   `maintainAspectRatio`（默认 true）、`smoothBitmapContent`、`showBusyCursor`、
//!   `loadForCompatibility`、`trustContent`。
//! - `load(url)` 加载；`unloadAndStop()` 卸载。
//! - `bytesLoaded`/`bytesTotal`/`percentLoaded`/`contentWidth`/`contentHeight`。
//! - 测量：未加载时 0×0；加载完成后为内容尺寸（`measure()` 语义）。
//!
//! `VideoDisplay`（`projects/mx/src/mx/controls/VideoDisplay.as`）：
//! - `source`、`autoPlay`（默认 false）、`autoRewind`、`maintainAspectRatio`、
//!   `volume`、`bufferTime`、`progressInterval`/`playheadUpdateInterval`、
//!   `totalTime`/`playheadTime`、`videoWidth`/`videoHeight`。
//! - 状态机：`state` 取 `disconnected|loading|playing|paused|stopped|buffering|seeking`。
//! - `play()`/`pause()`/`stop()`/`close()`/`attach_camera()`/`load()`。

use crate::core::{
    BuildCtx, Component, DrawOp, DrawScene, Event, EventKind, LayoutCtx, NodeId, Px, Size,
};

/// `SWFLoader` 加载状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadState {
    Unloaded,
    Loading,
    Loaded,
    Error,
}

#[derive(Clone, Debug)]
pub struct SWFLoader {
    pub source: String,
    pub auto_load: bool,
    pub scale_content: bool,
    pub maintain_aspect_ratio: bool,
    pub smooth_bitmap_content: bool,
    pub show_busy_cursor: bool,
    pub load_for_compatibility: bool,
    pub trust_content: bool,
    pub state: LoadState,
    pub bytes_loaded: f64,
    pub bytes_total: f64,
    pub content_width: Px,
    pub content_height: Px,
    pub error: Option<String>,
    pub load_count: usize,
}

impl Default for SWFLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl SWFLoader {
    pub fn new() -> Self {
        Self {
            source: String::new(),
            auto_load: true,
            scale_content: true,
            maintain_aspect_ratio: true,
            smooth_bitmap_content: false,
            show_busy_cursor: false,
            load_for_compatibility: false,
            trust_content: false,
            state: LoadState::Unloaded,
            bytes_loaded: 0.0,
            bytes_total: 0.0,
            content_width: 0.0,
            content_height: 0.0,
            error: None,
            load_count: 0,
        }
    }
    pub fn with_source(mut self, src: impl Into<String>) -> Self {
        self.source = src.into();
        self
    }
    pub fn with_content_size(mut self, w: Px, h: Px) -> Self {
        self.content_width = w;
        self.content_height = h;
        self
    }

    /// `load(url)`：开始加载。空 source 记为 error。
    pub fn load(&mut self, url: Option<&str>) {
        if let Some(u) = url {
            self.source = u.to_string();
        }
        self.load_count += 1;
        if self.source.trim().is_empty() {
            self.state = LoadState::Error;
            self.error = Some("source is empty".to_string());
            self.bytes_loaded = 0.0;
            self.bytes_total = 0.0;
            return;
        }
        self.state = LoadState::Loading;
        self.error = None;
        self.bytes_loaded = 0.0;
        // 简化模拟：按 source 长度给出字节总量。
        self.bytes_total = (self.source.len() * 1024) as f64;
    }

    /// 推进加载（宿主/测试驱动）：完成后设置 loaded 与内容尺寸。
    pub fn complete_load(&mut self, w: Px, h: Px) {
        if self.state == LoadState::Loading {
            self.state = LoadState::Loaded;
            self.bytes_loaded = self.bytes_total;
            self.content_width = w;
            self.content_height = h;
        }
    }

    /// `unloadAndStop()`。
    pub fn unload_and_stop(&mut self) {
        self.state = LoadState::Unloaded;
        self.bytes_loaded = 0.0;
        self.bytes_total = 0.0;
        self.content_width = 0.0;
        self.content_height = 0.0;
        self.error = None;
    }

    /// `percentLoaded`：0..100。
    pub fn percent_loaded(&self) -> f64 {
        if self.bytes_total <= 0.0 {
            return if self.state == LoadState::Loaded { 100.0 } else { 0.0 };
        }
        ((self.bytes_loaded / self.bytes_total) * 100.0).clamp(0.0, 100.0)
    }

    /// 计算内容在给定控件尺寸下的绘制矩形（`scaleContent` / `maintainAspectRatio`）。
    pub fn content_rect(&self, w: Px, h: Px) -> (Px, Px, Px, Px) {
        if !self.scale_content {
            return (0.0, 0.0, self.content_width, self.content_height);
        }
        if self.maintain_aspect_ratio && self.content_width > 0.0 && self.content_height > 0.0 {
            let sx = w / self.content_width;
            let sy = h / self.content_height;
            let s = sx.min(sy);
            let cw = self.content_width * s;
            let ch = self.content_height * s;
            ((w - cw) * 0.5, (h - ch) * 0.5, cw, ch)
        } else {
            (0.0, 0.0, w, h)
        }
    }
}

impl Component for SWFLoader {
    fn class_name(&self) -> &'static str {
        "mx.controls.SWFLoader"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        if self.auto_load && self.state == LoadState::Unloaded && !self.source.is_empty() {
            self.load(None);
        }
        ctx.tree.node_mut(id).text = self.source.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        if self.state == LoadState::Loaded {
            Size::new(self.content_width, self.content_height)
        } else {
            Size::default()
        }
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let mut ops: Vec<DrawOp> = Vec::new();
        match self.state {
            LoadState::Loaded => {
                let (x, y, cw, ch) = self.content_rect(w, h);
                ops.push(DrawOp::Rect {
                    x,
                    y,
                    w: cw,
                    h: ch,
                    fill: Some(0xFFE8EEF5),
                    border: Some((0xFF9AB0C8, 1.0)),
                });
            }
            LoadState::Loading => {
                ops.push(DrawOp::Rect {
                    x: 0.0,
                    y: 0.0,
                    w,
                    h,
                    fill: Some(0xFFF5F5F5),
                    border: Some((0xFFB0B0B0, 1.0)),
                });
            }
            LoadState::Error => {
                ops.push(DrawOp::Rect {
                    x: 0.0,
                    y: 0.0,
                    w,
                    h,
                    fill: Some(0xFFFDECEA),
                    border: Some((0xFFD08A80, 1.0)),
                });
            }
            LoadState::Unloaded => {}
        }
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click && self.auto_load && self.state == LoadState::Unloaded {
            self.load(None);
            ctx.tree
                .node_mut(id)
                .dirty
                .insert(crate::core::DirtyFlags::ALL);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// `VideoDisplay` 状态常量（对应 Flex `VideoPlayer` 常量）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoState {
    Disconnected,
    Loading,
    Playing,
    Paused,
    Stopped,
    Buffering,
    Seeking,
}

impl VideoState {
    pub fn as_str(self) -> &'static str {
        match self {
            VideoState::Disconnected => "disconnected",
            VideoState::Loading => "loading",
            VideoState::Playing => "playing",
            VideoState::Paused => "paused",
            VideoState::Stopped => "stopped",
            VideoState::Buffering => "buffering",
            VideoState::Seeking => "seeking",
        }
    }
}

/// Flex `VideoDisplay` 默认尺寸（10×10）。
pub const DEFAULT_VIDEO_WIDTH: Px = 10.0;
pub const DEFAULT_VIDEO_HEIGHT: Px = 10.0;

#[derive(Clone, Debug)]
pub struct VideoDisplay {
    pub source: String,
    pub auto_play: bool,
    pub auto_rewind: bool,
    pub maintain_aspect_ratio: bool,
    pub volume: f64,
    pub buffer_time: f64,
    pub progress_interval: u32,
    pub playhead_update_interval: u32,
    pub idle_timeout: u32,
    pub total_time: f64,
    pub playhead_time: f64,
    pub video_width: Px,
    pub video_height: Px,
    pub bytes_loaded: f64,
    pub bytes_total: f64,
    pub state: VideoState,
    pub camera_attached: bool,
    pub clicks: usize,
}

impl Default for VideoDisplay {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoDisplay {
    pub fn new() -> Self {
        Self {
            source: String::new(),
            auto_play: false,
            auto_rewind: false,
            maintain_aspect_ratio: false,
            volume: 1.0,
            buffer_time: 0.1,
            progress_interval: 250,
            playhead_update_interval: 250,
            idle_timeout: 300_000,
            total_time: f64::NAN,
            playhead_time: f64::NAN,
            video_width: 0.0,
            video_height: 0.0,
            bytes_loaded: 0.0,
            bytes_total: 0.0,
            state: VideoState::Disconnected,
            camera_attached: false,
            clicks: 0,
        }
    }
    pub fn with_source(mut self, src: impl Into<String>) -> Self {
        self.source = src.into();
        self
    }
    pub fn with_total_time(mut self, seconds: f64) -> Self {
        self.total_time = seconds;
        self
    }

    /// 当前是否播放中（`VideoDisplay.playing`）。
    pub fn is_playing(&self) -> bool {
        self.state == VideoState::Playing
    }

    /// `load()`：连接源。空源 → disconnected；有源 → loading 并（autoPlay 时）play。
    pub fn load_source(&mut self) {
        if self.source.trim().is_empty() && !self.camera_attached {
            self.state = VideoState::Disconnected;
            return;
        }
        self.state = VideoState::Loading;
        self.bytes_loaded = 0.0;
        self.bytes_total = if self.camera_attached {
            0.0
        } else {
            (self.source.len() * 4096) as f64
        };
        self.playhead_time = 0.0;
        if self.auto_play && !self.camera_attached {
            self.play();
        }
    }

    /// `play()`：未连接时先加载；已暂停则继续。
    pub fn play(&mut self) {
        if self.source.trim().is_empty() && !self.camera_attached {
            return;
        }
        if self.state == VideoState::Stopped || self.state == VideoState::Disconnected {
            self.playhead_time = 0.0;
        }
        self.state = VideoState::Playing;
    }

    /// `pause()`：播放中 → 暂停。
    pub fn pause(&mut self) {
        if self.state == VideoState::Playing {
            self.state = VideoState::Paused;
        }
    }

    /// `stop()`：停止并回到起点。
    pub fn stop(&mut self) {
        self.state = VideoState::Stopped;
        self.playhead_time = 0.0;
    }

    /// `close()`：断开并释放。
    pub fn close(&mut self) {
        self.state = VideoState::Disconnected;
        self.camera_attached = false;
        self.playhead_time = f64::NAN;
        self.total_time = f64::NAN;
    }

    /// `attachCamera()`。
    pub fn attach_camera(&mut self) {
        self.camera_attached = true;
        self.source.clear();
        self.state = VideoState::Playing;
    }

    /// `seek(seconds)`：设置播放头位置（夹紧到 `[0, totalTime]`）。
    pub fn seek(&mut self, seconds: f64) {
        let mut t = seconds.max(0.0);
        if self.total_time.is_finite() {
            t = t.min(self.total_time.max(0.0));
        }
        self.playhead_time = t;
        if self.state == VideoState::Playing {
            self.state = VideoState::Seeking;
            self.state = VideoState::Playing;
        }
    }

    /// 推进播放时间（宿主每帧调用）；到达末尾时按 `autoRewind` 回绕或转 stopped。
    pub fn advance_time(&mut self, dt: f64) {
        if self.state != VideoState::Playing {
            return;
        }
        let t = if self.playhead_time.is_nan() {
            0.0
        } else {
            self.playhead_time
        };
        let next = t + dt.max(0.0);
        if self.total_time.is_finite() && next >= self.total_time {
            if self.auto_rewind {
                self.playhead_time = 0.0;
            } else {
                self.playhead_time = self.total_time;
                self.state = VideoState::Stopped;
            }
        } else {
            self.playhead_time = next;
        }
    }

    /// 每帧加载进度推进（0..=1 比例）。
    pub fn advance_loading(&mut self, fraction: f64) {
        if !matches!(self.state, VideoState::Disconnected) && self.bytes_total > 0.0 {
            self.bytes_loaded = self.bytes_total * fraction.clamp(0.0, 1.0);
            if self.bytes_loaded >= self.bytes_total && self.bytes_total > 0.0 {
                if self.auto_play {
                    self.play();
                } else {
                    self.state = VideoState::Stopped;
                }
            }
        }
    }

    /// 内容矩形（`maintainAspectRatio` 语义）。
    pub fn content_rect(&self, w: Px, h: Px) -> (Px, Px, Px, Px) {
        if self.maintain_aspect_ratio && self.video_width > 0.0 && self.video_height > 0.0 {
            let s = (w / self.video_width).min(h / self.video_height);
            let cw = self.video_width * s;
            let ch = self.video_height * s;
            ((w - cw) * 0.5, (h - ch) * 0.5, cw, ch)
        } else {
            (0.0, 0.0, w, h)
        }
    }
}

impl Component for VideoDisplay {
    fn class_name(&self) -> &'static str {
        "mx.controls.VideoDisplay"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.source.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        if self.video_width > 0.0 && self.video_height > 0.0 {
            Size::new(self.video_width, self.video_height)
        } else {
            Size::new(DEFAULT_VIDEO_WIDTH, DEFAULT_VIDEO_HEIGHT)
        }
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let mut ops: Vec<DrawOp> = Vec::new();
        let (x, y, cw, ch) = self.content_rect(w, h);
        ops.push(DrawOp::Rect {
            x,
            y,
            w: cw,
            h: ch,
            fill: Some(0xFF101010),
            border: Some((0xFF303030, 1.0)),
        });
        if self.state == VideoState::Playing {
            // 播放指示（右上角小方块）。
            ops.push(DrawOp::Rect {
                x: cw - 12.0,
                y: 4.0,
                w: 8.0,
                h: 8.0,
                fill: Some(0xFF4CAF50),
                border: None,
            });
        }
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        match self.state {
            VideoState::Playing => self.pause(),
            VideoState::Paused | VideoState::Stopped | VideoState::Disconnected => {
                if self.state == VideoState::Disconnected
                    && (self.source.is_empty() || !self.auto_play)
                {
                    if !self.source.is_empty() {
                        self.load_source();
                    }
                }
                self.play();
            }
            _ => {}
        }
        ctx.tree
            .node_mut(id)
            .dirty
            .insert(crate::core::DirtyFlags::DISPLAY_LIST);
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
    use crate::core::UiRoot;

    #[test]
    fn swf_loader_lifecycle() {
        let mut l = SWFLoader::new().with_source("movie.swf").with_content_size(200.0, 100.0);
        assert_eq!(l.state, LoadState::Unloaded);
        l.load(None);
        assert_eq!(l.state, LoadState::Loading);
        assert_eq!(l.percent_loaded(), 0.0);
        l.complete_load(200.0, 100.0);
        assert_eq!(l.state, LoadState::Loaded);
        assert_eq!(l.percent_loaded(), 100.0);
        // 等比缩放：300x300 容器 → 300x150 居中。
        let (x, y, cw, ch) = l.content_rect(300.0, 300.0);
        assert_eq!((x, y, cw, ch), (0.0, 75.0, 300.0, 150.0));
        l.unload_and_stop();
        assert_eq!(l.state, LoadState::Unloaded);
        assert_eq!(l.content_width, 0.0);
    }

    #[test]
    fn swf_loader_autoloads_and_measures() {
        let mut root = UiRoot::new(300.0, 200.0);
        let id = root.mount(
            Some(Box::new(SWFLoader::new().with_source("a.swf").with_content_size(120.0, 60.0))),
            None,
        );
        root.tree
            .node_mut(id)
            .dirty
            .insert(crate::core::DirtyFlags::PROPERTIES);
        root.validate();
        let l = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<SWFLoader>())
            .unwrap();
        assert_eq!(l.state, LoadState::Loading);
        assert_eq!(root.tree.node(id).measured, Size::default());
    }

    #[test]
    fn video_display_state_machine() {
        let mut v = VideoDisplay::new().with_source("video.flv").with_total_time(10.0);
        assert_eq!(v.state, VideoState::Disconnected);
        v.play();
        assert_eq!(v.state, VideoState::Playing);
        assert_eq!(v.playhead_time, 0.0);
        v.advance_time(2.5);
        assert_eq!(v.playhead_time, 2.5);
        v.pause();
        assert_eq!(v.state, VideoState::Paused);
        assert!(!v.is_playing());
        v.play();
        v.seek(9.0);
        assert_eq!(v.playhead_time, 9.0);
        v.advance_time(2.0);
        // 到达末尾 → stopped。
        assert_eq!(v.state, VideoState::Stopped);
        assert_eq!(v.playhead_time, 10.0);
        v.stop();
        assert_eq!(v.playhead_time, 0.0);
    }

    #[test]
    fn video_display_autoplay_on_load() {
        let mut v = VideoDisplay::new().with_source("v.flv");
        v.auto_play = true;
        v.load_source();
        assert_eq!(v.state, VideoState::Playing);
        v.advance_loading(1.0);
        assert_eq!(v.bytes_loaded, v.bytes_total);
    }

    #[test]
    fn video_display_default_measure() {
        let mut root = UiRoot::new(100.0, 100.0);
        let id = root.mount(Some(Box::new(VideoDisplay::new())), None);
        root.validate();
        assert_eq!(root.tree.node(id).measured, Size::new(10.0, 10.0));
    }
}
