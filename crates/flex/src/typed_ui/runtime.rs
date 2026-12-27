//! 类型化 Flex 应用的通用运行时：组合 [`Program`] 与 CPU/GPU 绘制。
//!
//! 应用层只提供 `State` / `Message` / `update` / `view` 和背景色；视口 resize、
//! 点击派发、RGBA 帧缓冲与 `GpuScene` 场景维护都在这里完成，Web (wasm ABI)
//! 与原生窗口共用。

use crate::core::Color;
use crate::display::cpu::{paint_cpu_rgba, CpuTarget};
use crate::display::gpu::paint_gpu_into;
use rustflash_render::gpu::GpuScene;

use super::{Element, Program, TextKey};

/// 运行一个类型化 Flex 应用所需的通用宿主状态。
pub struct Runtime<State, Message> {
    program: Program<State, Message>,
    /// 布局尺寸（CSS 像素）；绘制倍率见 `scale`。
    width: usize,
    height: usize,
    /// 设备像素 / 布局像素的整数倍率（1 或 2）。
    scale: usize,
    background: Color,
    rgba: Vec<u8>,
    gpu: GpuScene,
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
            rgba: Vec::new(),
            gpu: GpuScene::new(),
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
        &self.rgba
    }

    pub fn gpu(&self) -> &GpuScene {
        &self.gpu
    }

    /// 向应用投递一条消息并重绘。
    pub fn send(&mut self, message: Message) {
        self.program.send(message);
        self.repaint();
    }

    /// 调整逻辑视口尺寸（CSS 像素）与绘制倍率，保留状态并重绘。
    pub fn resize(&mut self, width: usize, height: usize, scale: usize) {
        let width = width.max(1);
        let height = height.max(1);
        let scale = scale.max(1);
        if width == self.width && height == self.height && scale == self.scale && !self.rgba.is_empty() {
            return;
        }
        self.width = width;
        self.height = height;
        self.scale = scale;
        self.program.resize(width as f32, height as f32);
        self.repaint();
    }

    /// 重新生成 CPU RGBA 帧与 GPU 场景。
    pub fn repaint(&mut self) {
        let root_id = self.program.root_id();
        let rgba = {
            let root = self.program.root();
            paint_cpu_rgba(
                &root.tree,
                root_id,
                &CpuTarget::new(self.width, self.height).with_scale(self.scale),
            )
        };
        {
            let root = self.program.root();
            paint_gpu_into(
                &root.tree,
                root_id,
                &mut self.gpu,
                self.width,
                self.height,
                self.background.to_argb(),
                self.scale,
            );
        }
        self.rgba = rgba;
    }

    /// 指针按下；命中 `on_drag_at` 控件时开始拖动并重绘。
    pub fn pointer_down(&mut self, x: f32, y: f32) -> bool {
        let changed = self.program.pointer_down(x, y);
        if changed {
            self.repaint();
        }
        changed
    }

    /// 指针移动；正在拖动时更新控件值并重绘。
    pub fn pointer_move(&mut self, x: f32, y: f32) -> bool {
        let changed = self.program.pointer_move(x, y);
        if changed {
            self.repaint();
        }
        changed
    }

    /// 指针离开视口，清除悬停高亮而不中断正在进行的拖拽。
    pub fn pointer_leave(&mut self) -> bool {
        let changed = self.program.pointer_leave();
        if changed {
            self.repaint();
        }
        changed
    }

    /// 派发鼠标滚轮；`delta` 为滚轮行数，正值向下滚动。被控件消费时重绘。
    pub fn wheel(&mut self, x: f32, y: f32, delta: f32) -> bool {
        let changed = self.program.wheel(x, y, delta);
        if changed {
            self.repaint();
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
            self.repaint();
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
            self.repaint();
        }
        changed
    }

    /// 向焦点输入框插入文本并重绘。
    pub fn insert_text(&mut self, text: &str) -> bool {
        let changed = self.program.insert_text(text);
        if changed {
            self.repaint();
        }
        changed
    }

    /// 同步焦点输入框全文与选区（char 索引）并重绘。
    pub fn set_focused_text(&mut self, text: &str, caret: usize, anchor: usize) -> bool {
        let changed = self.program.set_focused_text(text, caret, anchor);
        if changed {
            self.repaint();
        }
        changed
    }

    /// 派发编辑按键并重绘。
    pub fn text_key(&mut self, key: TextKey, shift: bool, ctrl: bool) -> bool {
        let changed = self.program.text_key(key, shift, ctrl);
        if changed {
            self.repaint();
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
            self.repaint();
        }
        changed
    }

    /// 剪切选中文本。
    pub fn cut_selection(&mut self) -> Option<String> {
        let cut = self.program.cut_selection();
        if cut.is_some() {
            self.repaint();
        }
        cut
    }
}
