//! 类型化 Flex 应用的通用运行时：组合 [`Program`] 与 CPU/GPU 绘制。
//!
//! 应用层只提供 `State` / `Message` / `update` / `view` 和背景色；视口 resize、
//! 点击派发、RGBA 帧缓冲与 `GpuScene` 场景维护都在这里完成，Web (wasm ABI)
//! 与原生窗口共用。

use crate::core::{Color, Rect};
use crate::display::cpu::CpuPainter;
use crate::display::gpu::paint_gpu_into;
use rustflash_render::gpu::GpuScene;

use super::{Element, Program, TextKey};
use rustflash_render::geom::SRect;

/// Which output buffers a host consumes. `Both` is the compatibility default;
/// web and native hosts can select one backend after renderer detection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderBackend {
    Cpu,
    Gpu,
    Both,
}

impl RenderBackend {
    fn includes_cpu(self) -> bool {
        matches!(self, Self::Cpu | Self::Both)
    }
    fn includes_gpu(self) -> bool {
        matches!(self, Self::Gpu | Self::Both)
    }
}

/// 运行一个类型化 Flex 应用所需的通用宿主状态。
pub struct Runtime<State, Message> {
    program: Program<State, Message>,
    /// 布局尺寸（CSS 像素）；绘制倍率见 `scale`。
    width: usize,
    height: usize,
    /// 设备像素 / 布局像素的整数倍率（1 或 2）。
    scale: usize,
    background: Color,
    cpu: CpuPainter,
    gpu: GpuScene,
    backend: RenderBackend,
    /// Last presented device-pixel rectangle, shared with host dirty blits.
    dirty_rect: Option<SRect>,
    frame_id: u64,
}

impl<State, Message> Runtime<State, Message>
where
    State: 'static,
    Message: 'static,
{
    pub fn new(
        width: usize,
        height: usize,
        background: Color,
        state: State,
        update: impl FnMut(&mut State, Message) + 'static,
        view: impl Fn(&State) -> Element<Message> + 'static,
    ) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let program = Program::new_sized(width as f32, height as f32, state, update, view);
        let mut app = Self {
            program,
            width,
            height,
            scale: 1,
            background,
            cpu: CpuPainter::new(width, height, 1, background.to_argb()),
            gpu: GpuScene::new(),
            backend: RenderBackend::Both,
            dirty_rect: None,
            frame_id: 0,
        };
        app.repaint();
        app
    }

    /// 帧缓冲（设备像素）宽：布局宽 × `scale`。
    pub fn width(&self) -> usize {
        self.width * self.scale
    }

    /// 帧缓冲（设备像素）高：布局高 × `scale`。
    pub fn height(&self) -> usize {
        self.height * self.scale
    }

    pub fn logical_width(&self) -> usize {
        self.width
    }

    pub fn logical_height(&self) -> usize {
        self.height
    }

    pub fn scale(&self) -> usize {
        self.scale
    }

    pub fn background(&self) -> Color {
        self.background
    }

    pub fn state(&self) -> &State {
        self.program.state()
    }

    pub fn state_mut(&mut self) -> &mut State {
        self.program.state_mut()
    }

    pub fn program(&self) -> &Program<State, Message> {
        &self.program
    }

    pub fn program_mut(&mut self) -> &mut Program<State, Message> {
        &mut self.program
    }

    pub fn rgba(&self) -> &[u8] {
        self.cpu.rgba()
    }

    pub fn gpu(&self) -> &GpuScene {
        &self.gpu
    }

    pub fn backend(&self) -> RenderBackend {
        self.backend
    }

    /// Select the active output backend. Switching backends performs a full
    /// paint of the newly active output so fallback never displays stale data.
    pub fn set_backend(&mut self, backend: RenderBackend) {
        if self.backend == backend {
            return;
        }
        self.backend = backend;
        self.repaint();
    }

    pub fn dirty_rect(&self) -> Option<SRect> {
        self.dirty_rect
    }

    /// 切换 CPU 后端的抗锯齿质量（供宿主在拖动期间临时关闭以提升帧率）。
    /// 只影响 CPU 软件光栅；GPU 场景生成不走该开关。下一次重绘生效。
    pub fn set_cpu_antialias(&mut self, antialias: bool) {
        if self.cpu.antialias() != antialias {
            self.cpu.set_antialias(antialias);
        }
    }

    pub fn frame_id(&self) -> u64 {
        self.frame_id
    }

    /// 向应用投递一条消息并重绘。
    pub fn send(&mut self, message: Message) {
        self.program.send(message);
        self.repaint_pending();
    }

    /// 调整逻辑视口尺寸（CSS 像素）与绘制倍率，保留状态并重绘。
    pub fn resize(&mut self, width: usize, height: usize, scale: usize) {
        let width = width.max(1);
        let height = height.max(1);
        let scale = scale.max(1);
        if width == self.width && height == self.height && scale == self.scale {
            // Layout queries happen on every native mouse event. A GPU-only
            // host may not have a CPU framebuffer, but that must not turn an
            // unchanged resize into another full repaint.
            if self.backend.includes_cpu() && !self.cpu.is_initialized() {
                self.repaint();
            }
            return;
        }
        self.width = width;
        self.height = height;
        self.scale = scale;
        self.program.resize(width as f32, height as f32);
        self.repaint();
    }

    /// Force a full present of the active backend(s). Initialization and the
    /// compatibility `Both` mode still produce both outputs; a selected CPU or
    /// GPU host does not pay for the other backend on every update.
    pub fn repaint(&mut self) {
        self.cpu.resize(self.width, self.height, self.scale, self.background.to_argb());
        if self.backend.includes_cpu() {
            let root = self.program.root();
            self.cpu.paint_full(&root.tree, self.program.root_id());
        }
        if self.backend.includes_gpu() {
            self.repaint_gpu();
        }
        self.dirty_rect = Some(SRect::new(0, 0, self.width() as i32, self.height() as i32));
        self.frame_id = self.frame_id.wrapping_add(1);
        // A full present also acknowledges any region queued by Program.
        let _ = self.program.take_repaint_region();
    }

    fn repaint_gpu(&mut self) {
        let root = self.program.root();
        paint_gpu_into(
            &root.tree,
            self.program.root_id(),
            &mut self.gpu,
            self.width,
            self.height,
            self.background.to_argb(),
            self.scale,
        );
    }

    /// Consume the Program's dirty region. Unchanged messages are a no-op;
    /// only the selected backend is regenerated.
    pub fn repaint_pending(&mut self) -> bool {
        let Some(region) = self.program.take_repaint_region() else {
            return false;
        };
        let full = region.x <= 0.0
            && region.y <= 0.0
            && region.x + region.w >= self.width as f32
            && region.y + region.h >= self.height as f32;
        let mut device = if full {
            SRect::new(0, 0, self.width() as i32, self.height() as i32)
        } else {
            logical_to_device(region, self.width, self.height, self.scale, 2)
        };
        if self.backend.includes_cpu() {
            self.cpu.resize(self.width, self.height, self.scale, self.background.to_argb());
            let needs_full = full || !self.cpu.is_initialized();
            {
                let root = self.program.root();
                if needs_full {
                    self.cpu.paint_full(&root.tree, self.program.root_id());
                    device = SRect::new(0, 0, self.width() as i32, self.height() as i32);
                } else {
                    self.cpu.paint_region(&root.tree, self.program.root_id(), region);
                }
            }
        }
        if self.backend.includes_gpu() {
            self.repaint_gpu();
        }
        self.dirty_rect = Some(device);
        self.frame_id = self.frame_id.wrapping_add(1);
        true
    }

    /// 指针按下；命中 `on_drag_at` 控件时开始拖动并重绘。
    pub fn pointer_down(&mut self, x: f32, y: f32) -> bool {
        self.pointer_down_with_modifiers(x, y, false, false)
    }

    /// 带 Shift/Ctrl 修饰键的指针按下（供地图框选/多选等控件使用）。
    pub fn pointer_down_with_modifiers(&mut self, x: f32, y: f32, shift: bool, ctrl: bool) -> bool {
        let changed = self.program.pointer_down_with_modifiers(x, y, shift, ctrl);
        if changed {
            self.repaint_pending();
        }
        changed
    }

    /// 指针移动；正在拖动时更新控件值并重绘。
    pub fn pointer_move(&mut self, x: f32, y: f32) -> bool {
        self.pointer_move_with_modifiers(x, y, false, false)
    }

    /// 带 Shift/Ctrl 修饰键的指针移动入口。
    pub fn pointer_move_with_modifiers(&mut self, x: f32, y: f32, shift: bool, ctrl: bool) -> bool {
        let changed = self.program.pointer_move_with_modifiers(x, y, shift, ctrl);
        if changed {
            self.repaint_pending();
        }
        changed
    }

    /// 指针离开视口，清除悬停高亮而不中断正在进行的拖拽。
    pub fn pointer_leave(&mut self) -> bool {
        let changed = self.program.pointer_leave();
        if changed {
            self.repaint_pending();
        }
        changed
    }

    /// 派发鼠标滚轮；`delta` 为滚轮行数，正值向下滚动。被控件消费时重绘。
    pub fn wheel(&mut self, x: f32, y: f32, delta: f32) -> bool {
        let changed = self.program.wheel(x, y, delta);
        if changed {
            self.repaint_pending();
        }
        changed
    }

    /// 在逻辑坐标 `(x, y)` 处派发点击；命中带消息的控件并触发 `update` 时返回 `true`。
    pub fn pointer_up(&mut self, x: f32, y: f32) -> bool {
        self.pointer_up_with_modifiers(x, y, false, false)
    }

    /// 在逻辑坐标 `(x, y)` 处派发点击，并携带 Shift/Ctrl 修饰键。
    pub fn pointer_up_with_modifiers(&mut self, x: f32, y: f32, shift: bool, ctrl: bool) -> bool {
        let changed = self.program.pointer_up_with_modifiers(x, y, shift, ctrl);
        if changed {
            self.repaint_pending();
        }
        changed
    }

    /// `pointer_up` 的别名。
    pub fn click(&mut self, x: f32, y: f32) -> bool {
        self.pointer_up(x, y)
    }

    // ------------------------------------------------------------------
    // 文本输入代理（Web textarea / 原生键盘共用）
    // ------------------------------------------------------------------

    /// 当前获得焦点的输入框序号。
    pub fn focused_input(&self) -> Option<usize> {
        self.program.focused_input()
    }

    /// 输入框总数。
    pub fn input_count(&self) -> usize {
        self.program.input_count()
    }

    /// 焦点输入框是否多行。
    pub fn focused_multiline(&self) -> Option<bool> {
        self.program.focused_multiline()
    }

    /// 焦点输入框文本；无焦点时为 `None`。
    pub fn focused_text(&self) -> Option<&str> {
        self.program.focused_text()
    }

    /// 焦点输入框选区（char 索引：(start, end)）；无焦点时为 `None`。
    pub fn focused_selection(&self) -> Option<(usize, usize)> {
        self.program.focused_selection()
    }

    /// 焦点输入框当前光标位置（char 索引）。
    pub fn focused_caret(&self) -> Option<usize> {
        let idx = self.program.focused_input()?;
        let _ = idx;
        self.program.focused_selection().map(|(_, e)| e)
    }

    /// 推进输入光标闪烁；只在相位改变时重绘。
    pub fn tick_caret(&mut self, dt_ms: f32) -> bool {
        let changed = self.program.tick_caret(dt_ms);
        if changed {
            self.repaint_pending();
        }
        changed
    }

    /// 向焦点输入框插入文本并重绘。
    pub fn insert_text(&mut self, text: &str) -> bool {
        let changed = self.program.insert_text(text);
        if changed {
            self.repaint_pending();
        }
        changed
    }

    /// 同步焦点输入框全文与选区（char 索引）并重绘。
    pub fn set_focused_text(&mut self, text: &str, caret: usize, anchor: usize) -> bool {
        let changed = self.program.set_focused_text(text, caret, anchor);
        if changed {
            self.repaint_pending();
        }
        changed
    }

    /// 派发编辑按键并重绘。
    pub fn text_key(&mut self, key: TextKey, shift: bool, ctrl: bool) -> bool {
        let changed = self.program.text_key(key, shift, ctrl);
        if changed {
            self.repaint_pending();
        }
        changed
    }

    /// 焦点输入框选中文本。
    pub fn selection_text(&self) -> Option<String> {
        self.program.selection_text()
    }

    /// 全选焦点输入框文本。
    pub fn select_all(&mut self) -> bool {
        let changed = self.program.select_all();
        if changed {
            self.repaint_pending();
        }
        changed
    }

    /// 剪切选中文本。
    pub fn cut_selection(&mut self) -> Option<String> {
        let cut = self.program.cut_selection();
        if cut.is_some() {
            self.repaint_pending();
        }
        cut
    }
}

fn logical_to_device(
    region: Rect,
    logical_width: usize,
    logical_height: usize,
    scale: usize,
    padding: i32,
) -> SRect {
    let scale = scale.max(1) as i32;
    let w = (logical_width as i32).saturating_mul(scale);
    let h = (logical_height as i32).saturating_mul(scale);
    let x0 = ((region.x * scale as f32).floor() as i32 - padding).clamp(0, w);
    let y0 = ((region.y * scale as f32).floor() as i32 - padding).clamp(0, h);
    let x1 = (((region.x + region.w) * scale as f32).ceil() as i32 + padding).clamp(0, w);
    let y1 = (((region.y + region.h) * scale as f32).ceil() as i32 + padding).clamp(0, h);
    if x1 <= x0 || y1 <= y0 {
        SRect::new(0, 0, w, h)
    } else {
        SRect::new(x0, y0, x1, y1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct State {
        count: usize,
    }
    enum Msg {
        Inc,
    }
    fn update(state: &mut State, message: Msg) {
        match message {
            Msg::Inc => state.count += 1,
        }
    }
    fn view(state: &State) -> Element<Msg> {
        crate::typed_ui::column![crate::typed_ui::text(format!("count={}", state.count))
            .key("count")
            .size(80.0, 20.0)]
    }

    #[test]
    fn backend_selection_skips_inactive_output() {
        let mut app = Runtime::new(
            200,
            100,
            Color::from_rgb(245, 247, 250),
            State::default(),
            update,
            view,
        );
        app.set_backend(RenderBackend::Cpu);
        let scene = app.gpu().scene_id;
        let frame = app.frame_id();
        app.send(Msg::Inc);
        assert_eq!(app.gpu().scene_id, scene, "CPU-only update rebuilt GPU scene");
        assert!(app.frame_id() > frame);
        let rgba = app.rgba().to_vec();
        app.set_backend(RenderBackend::Gpu);
        let scene = app.gpu().scene_id;
        app.send(Msg::Inc);
        assert_eq!(app.rgba(), rgba.as_slice(), "GPU-only update changed CPU buffer");
        assert_ne!(app.gpu().scene_id, scene);
    }

    #[test]
    fn unchanged_resize_does_not_repaint_gpu_host() {
        let mut app = Runtime::new(
            200,
            100,
            Color::from_rgb(245, 247, 250),
            State::default(),
            update,
            view,
        );
        app.set_backend(RenderBackend::Gpu);
        // Changing scale clears the inactive CPU buffer in GPU-only mode.
        app.resize(200, 100, 2);
        let frame = app.frame_id();
        app.resize(200, 100, 2);
        assert_eq!(app.frame_id(), frame, "layout query triggered a full repaint");
    }

    #[test]
    fn dirty_cpu_repaint_matches_full_present() {
        let mut app = Runtime::new(
            200,
            100,
            Color::from_rgb(245, 247, 250),
            State::default(),
            update,
            view,
        );
        app.set_backend(RenderBackend::Cpu);
        app.send(Msg::Inc);
        let partial = app.rgba().to_vec();
        let dirty = app.dirty_rect().expect("dirty rectangle");
        assert!(dirty.xmin > 0 || dirty.ymin > 0 || dirty.xmax < 200 || dirty.ymax < 100,
            "expected a local rather than full dirty rectangle: {dirty:?}");
        app.repaint();
        assert_eq!(partial, app.rgba());
    }
}
