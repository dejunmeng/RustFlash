//! mx.preloaders.*：预加载器（`DownloadProgressBar` / `Preloader`）。
//!
//! 对齐 Flex SDK `mx.preloaders.DownloadProgressBar`：
//! - 监听下载进度：`bytes_loaded`/`bytes_total`/`percent`（0..100），
//!   `show()`/`hide()`，完成后 `complete = true`。
//! - 自绘：居中进度条 + 百分比标签（`"Loading 42%"`）。
//! - `Preloader`：应用启动前的最小进度显示（`init_progress`/`done`）。

use crate::core::{
    BuildCtx, Component, DirtyFlags, DrawOp, DrawScene, LayoutCtx, NodeId, Px, SimpleFontMetrics,
    Size, TextMeasurer,
};

/// `mx.preloaders.DownloadProgressBar`。
#[derive(Clone, Debug)]
pub struct DownloadProgressBar {
    pub bytes_loaded: f64,
    pub bytes_total: f64,
    pub percent: f64,
    pub visible: bool,
    pub complete: bool,
    /// 进度条宽高。
    pub bar_width: Px,
    pub bar_height: Px,
    pub font_size: Px,
    pub show_label: bool,
    pub label: String,
    pub progress_events: usize,
}

impl Default for DownloadProgressBar {
    fn default() -> Self {
        Self::new()
    }
}

impl DownloadProgressBar {
    pub fn new() -> Self {
        Self {
            bytes_loaded: 0.0,
            bytes_total: 0.0,
            percent: 0.0,
            visible: true,
            complete: false,
            bar_width: 200.0,
            bar_height: 12.0,
            font_size: 11.0,
            show_label: true,
            label: String::new(),
            progress_events: 0,
        }
    }

    /// 接收下载进度（字节）。
    pub fn set_progress(&mut self, bytes_loaded: f64, bytes_total: f64) {
        self.bytes_loaded = bytes_loaded.max(0.0);
        self.bytes_total = bytes_total.max(0.0);
        self.percent = if self.bytes_total > 0.0 {
            ((self.bytes_loaded / self.bytes_total) * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        self.progress_events += 1;
        self.complete = false;
    }

    /// 直接设置百分比（0..100）。
    pub fn set_percent(&mut self, percent: f64) {
        self.percent = percent.clamp(0.0, 100.0);
        self.progress_events += 1;
        self.complete = self.percent >= 100.0;
    }

    /// `hide()`：完成并隐藏进度条。
    pub fn hide(&mut self) {
        self.complete = true;
        self.percent = 100.0;
        self.visible = false;
    }

    /// `show()`：显示进度条。
    pub fn show(&mut self) {
        self.visible = true;
    }

    /// 标签文本：`"Loading 42%"`。
    pub fn display_label(&self) -> String {
        if !self.label.is_empty() {
            return self.label.clone();
        }
        format!("Loading {:.0}%", self.percent)
    }
}

impl Component for DownloadProgressBar {
    fn class_name(&self) -> &'static str {
        "mx.preloaders.DownloadProgressBar"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.explicit = Size::new(f32::NAN, f32::NAN);
        n.include_in_layout = false;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.visible = self.visible;
        n.style_overrides.insert(
            "preloadPercent".to_string(),
            crate::core::StyleValue::Number(self.percent as f32),
        );
    }
    fn measure(&mut self, _id: NodeId, ctx: &mut LayoutCtx) -> Size {
        ctx.available
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        if !self.visible {
            ctx.tree.node_mut(id).custom_draw = None;
            return;
        }
        let stage_w = w.max(ctx.available.w);
        let stage_h = h.max(ctx.available.h);
        let bw = self.bar_width.min(stage_w - 20.0).max(40.0);
        let bx = ((stage_w - bw) * 0.5).max(0.0);
        let by = ((stage_h - self.bar_height) * 0.5).max(0.0);
        let mut ops = vec![
            DrawOp::Rect {
                x: bx,
                y: by,
                w: bw,
                h: self.bar_height,
                fill: Some(0xFFE0_E0E0),
                border: Some((0xFF99_9999, 1.0)),
            },
            DrawOp::Rect {
                x: bx,
                y: by,
                w: bw * (self.percent as f32 / 100.0).clamp(0.0, 1.0),
                h: self.bar_height,
                fill: Some(0xFF3D_7CC8),
                border: None,
            },
        ];
        if self.show_label {
            let text = self.display_label();
            let m = SimpleFontMetrics.measure(&text, self.font_size);
            ops.push(DrawOp::Text {
                pivot_x: (stage_w - m.w) * 0.5,
                pivot_y: by + self.bar_height + 6.0,
                offset_x: 0.0,
                offset_y: 0.0,
                text,
                w: m.w,
                h: m.h,
                size: self.font_size,
                color: 0xFF33_3333,
                angle_deg: 0.0,
            });
        }
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// `mx.preloaders.Preloader`：应用启动前的最小进度显示。
#[derive(Clone, Debug)]
pub struct Preloader {
    pub bytes_loaded: f64,
    pub bytes_total: f64,
    pub init_progress: f64,
    pub done: bool,
    pub visible: bool,
}

impl Default for Preloader {
    fn default() -> Self {
        Self::new()
    }
}

impl Preloader {
    pub fn new() -> Self {
        Self {
            bytes_loaded: 0.0,
            bytes_total: 0.0,
            init_progress: 0.0,
            done: false,
            visible: true,
        }
    }
    /// `update(loaded, total, init)` 风格的进度更新。
    pub fn update(&mut self, bytes_loaded: f64, bytes_total: f64, init_progress: f64) {
        self.bytes_loaded = bytes_loaded;
        self.bytes_total = bytes_total;
        self.init_progress = init_progress.clamp(0.0, 100.0);
    }
    /// `complete()`：应用初始化完成，隐藏预加载器。
    pub fn complete(&mut self) {
        self.done = true;
        self.init_progress = 100.0;
        self.visible = false;
    }
    /// 综合进度（0..100）：下载 0..50，初始化 0..50？
    /// 对齐 Flex：`percent = bytes_loaded/bytes_total*50 + init_progress*0.5` 的常用近似。
    pub fn percent(&self) -> f64 {
        let dl = if self.bytes_total > 0.0 {
            (self.bytes_loaded / self.bytes_total).clamp(0.0, 1.0) * 100.0
        } else {
            100.0
        };
        (dl * 0.5 + self.init_progress * 0.5).clamp(0.0, 100.0)
    }
}

impl Component for Preloader {
    fn class_name(&self) -> &'static str {
        "mx.preloaders.Preloader"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.explicit = Size::new(f32::NAN, f32::NAN);
        n.include_in_layout = false;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).visible = self.visible;
    }
    fn measure(&mut self, _id: NodeId, ctx: &mut LayoutCtx) -> Size {
        ctx.available
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        if !self.visible {
            ctx.tree.node_mut(id).custom_draw = None;
            return;
        }
        let stage_w = w.max(ctx.available.w);
        let stage_h = h.max(ctx.available.h);
        let pct = self.percent() as f32 / 100.0;
        let ops = vec![
            DrawOp::Rect {
                x: 0.0,
                y: 0.0,
                w: stage_w,
                h: stage_h,
                fill: Some(0xFFEF_EFEF),
                border: None,
            },
            DrawOp::Rect {
                x: stage_w * 0.25,
                y: stage_h * 0.5,
                w: stage_w * 0.5,
                h: 10.0,
                fill: Some(0xFFD8_D8D8),
                border: Some((0xFF99_9999, 1.0)),
            },
            DrawOp::Rect {
                x: stage_w * 0.25,
                y: stage_h * 0.5,
                w: stage_w * 0.5 * pct,
                h: 10.0,
                fill: Some(0xFF3D_7CC8),
                border: None,
            },
        ];
        let n = ctx.tree.node_mut(id);
        n.custom_draw = Some(DrawScene::new(ops));
        n.dirty.insert(DirtyFlags::DISPLAY_LIST);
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
    fn download_progress_bar_progress_and_drawing() {
        let mut root = UiRoot::new(400.0, 300.0);
        let id = root.mount(Some(Box::new(DownloadProgressBar::new())), None);
        root.validate();
        {
            let comp = root.component_mut(id).unwrap().as_any_mut().unwrap();
            let b = comp.downcast_mut::<DownloadProgressBar>().unwrap();
            b.set_progress(50.0, 200.0);
            assert_eq!(b.percent, 25.0);
            assert_eq!(b.display_label(), "Loading 25%");
            b.show();
            b.set_percent(100.0);
            assert!(b.complete);
            b.hide();
            assert!(!b.visible);
        }
        root.tree.node_mut(id).dirty.insert(DirtyFlags::DISPLAY_LIST);
        root.validate();
        assert!(root.tree.node(id).custom_draw.is_none());
    }

    #[test]
    fn download_progress_bar_centers_bar_ops() {
        let mut root = UiRoot::new(400.0, 300.0);
        let id = root.mount(Some(Box::new(DownloadProgressBar::new())), None);
        root.validate();
        {
            let comp = root.component_mut(id).unwrap().as_any_mut().unwrap();
            let b = comp.downcast_mut::<DownloadProgressBar>().unwrap();
            b.set_percent(50.0);
        }
        root.tree.node_mut(id).dirty.insert(DirtyFlags::DISPLAY_LIST);
        root.validate();
        let scene = root.tree.node(id).custom_draw.clone().unwrap();
        // 背景条 + 填充条 + 文本。
        assert_eq!(scene.ops.len(), 3);
        match &scene.ops[0] {
            DrawOp::Rect { x, y, w, h, .. } => {
                assert_eq!(*w, 200.0);
                assert_eq!(*h, 12.0);
                assert!((*x - 100.0).abs() < 1e-3);
                assert!((*y - 144.0).abs() < 1e-3);
            }
            _ => panic!("expected rect"),
        }
        match &scene.ops[1] {
            DrawOp::Rect { w, .. } => assert!((*w - 100.0).abs() < 1e-3),
            _ => panic!("expected fill rect"),
        }
    }

    #[test]
    fn preloader_progress_mix_and_complete() {
        let mut p = Preloader::new();
        p.update(50.0, 100.0, 0.0);
        assert!((p.percent() - 25.0).abs() < 1e-6);
        p.update(100.0, 100.0, 80.0);
        assert!((p.percent() - 90.0).abs() < 1e-6);
        p.complete();
        assert!(p.done);
        assert!(!p.visible);
        assert_eq!(p.percent(), 100.0);
    }
}
