//! flexlib.mdi.effects：MDI 效果描述符与默认效果工厂。
//!
//! Legacy 的 `IMDIEffectsDescriptor` 返回 `mx.effects.Effect`（Move /
//! Resize / Parallel / Sequence / Blur 等）。Rust 侧没有 Flash 效果引擎，
//! 因此以 [`MDIEffectPlan`] 描述效果计划：调用方按 `duration` 对
//! Move/Resize 做插值，或直接取目标值应用到 [`MDIWindow`]。
//! 平铺/层叠仍返回 [`MDIGroupEffectItem`] 列表，与 Legacy 的
//! `getTileEffect` / `getCascadeEffect` 入参一致。

use crate::flexlib::containers::MDIWindow;
use crate::flexlib::mdi::effect_classes::MDIGroupEffectItem;

/// 效果计划（对应 Legacy 的 Effect 树）。
#[derive(Clone, Debug, PartialEq)]
pub enum MDIEffectPlan {
    /// 无动画（Legacy 返回空 `Effect`）。
    None,
    /// `Move`：移动到目标位置。
    Move { x_to: f32, y_to: f32, duration: f32 },
    /// `Resize`：缩放至目标尺寸（`None` 保持原值）。
    Resize {
        width_to: Option<f32>,
        height_to: Option<f32>,
        duration: f32,
    },
    /// `Parallel`：子效果同时进行。
    Parallel(Vec<MDIEffectPlan>),
    /// `Sequence`：子效果依次进行。
    Sequence(Vec<MDIEffectPlan>),
    /// `Blur`：模糊过渡。
    Blur {
        blur_from: f32,
        blur_to: f32,
        duration: f32,
    },
    /// 在子效果开始/结束时触发最小化窗口重排（MDIRelationalEffects）。
    Retile { inner: Box<MDIEffectPlan>, when: RetileWhen },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetileWhen {
    Start,
    End,
}

impl MDIEffectPlan {
    pub fn none() -> Self {
        MDIEffectPlan::None
    }
    pub fn move_to(x_to: f32, y_to: f32, duration: f32) -> Self {
        MDIEffectPlan::Move { x_to, y_to, duration }
    }
    pub fn resize_to(width_to: Option<f32>, height_to: Option<f32>, duration: f32) -> Self {
        MDIEffectPlan::Resize { width_to, height_to, duration }
    }
    pub fn parallel(children: Vec<MDIEffectPlan>) -> Self {
        MDIEffectPlan::Parallel(children)
    }
    pub fn sequence(children: Vec<MDIEffectPlan>) -> Self {
        MDIEffectPlan::Sequence(children)
    }
    pub fn blur(blur_from: f32, blur_to: f32, duration: f32) -> Self {
        MDIEffectPlan::Blur { blur_from, blur_to, duration }
    }
    pub fn is_none(&self) -> bool {
        matches!(self, MDIEffectPlan::None)
    }
    /// 深度遍历计划中的所有子效果（用于断言/调试）。
    pub fn leaves(&self) -> Vec<&MDIEffectPlan> {
        match self {
            MDIEffectPlan::Parallel(c) | MDIEffectPlan::Sequence(c) => {
                c.iter().flat_map(|p| p.leaves()).collect()
            }
            MDIEffectPlan::Retile { inner, .. } => inner.leaves(),
            leaf => vec![leaf],
        }
    }
    /// 计划的总时长（Parallel 取最长，Sequence 求和）。
    pub fn total_duration(&self) -> f32 {
        match self {
            MDIEffectPlan::None => 0.0,
            MDIEffectPlan::Move { duration, .. }
            | MDIEffectPlan::Resize { duration, .. }
            | MDIEffectPlan::Blur { duration, .. } => *duration,
            MDIEffectPlan::Parallel(c) => c.iter().map(|p| p.total_duration()).fold(0.0, f32::max),
            MDIEffectPlan::Sequence(c) => c.iter().map(|p| p.total_duration()).sum(),
            MDIEffectPlan::Retile { inner, .. } => inner.total_duration(),
        }
    }
}

/// MDI 效果描述接口（对应 `IMDIEffectsDescriptor`）。
pub trait IMDIEffectsDescriptor {
    fn name(&self) -> &str;
    fn duration(&self) -> f32 {
        10.0
    }
    fn get_window_add_effect(&self, _window: &MDIWindow) -> MDIEffectPlan {
        MDIEffectPlan::none()
    }
    fn get_window_minimize_effect(
        &self,
        window: &MDIWindow,
        move_to: Option<(f32, f32)>,
    ) -> MDIEffectPlan {
        let mut children = vec![MDIEffectPlan::resize_to(
            Some(window.min_width),
            Some(window.minimize_height()),
            self.duration(),
        )];
        if let Some((x, y)) = move_to {
            children.push(MDIEffectPlan::move_to(x, y, self.duration()));
        }
        MDIEffectPlan::parallel(children)
    }
    fn get_window_restore_effect(
        &self,
        _window: &MDIWindow,
        restore_to: (f32, f32, f32, f32),
    ) -> MDIEffectPlan {
        MDIEffectPlan::parallel(vec![
            MDIEffectPlan::resize_to(Some(restore_to.2), Some(restore_to.3), self.duration()),
            MDIEffectPlan::move_to(restore_to.0, restore_to.1, self.duration()),
        ])
    }
    fn get_window_maximize_effect(
        &self,
        _window: &MDIWindow,
        container_width: f32,
        container_height: f32,
        bottom_offset: f32,
    ) -> MDIEffectPlan {
        MDIEffectPlan::parallel(vec![
            MDIEffectPlan::resize_to(
                Some(container_width),
                Some((container_height - bottom_offset).max(0.0)),
                self.duration(),
            ),
            MDIEffectPlan::move_to(0.0, 0.0, self.duration()),
        ])
    }
    fn get_window_close_effect(&self, window: &MDIWindow) -> MDIEffectPlan {
        // Legacy 返回一个保持当前尺寸的 Resize，保证 EFFECT_END 触发。
        MDIEffectPlan::resize_to(Some(window.width), Some(window.height), self.duration())
    }
    fn get_window_focus_start_effect(&self, _window: &MDIWindow) -> MDIEffectPlan {
        MDIEffectPlan::none()
    }
    fn get_window_focus_end_effect(&self, _window: &MDIWindow) -> MDIEffectPlan {
        MDIEffectPlan::none()
    }
    fn get_window_drag_start_effect(&self, _window: &MDIWindow) -> MDIEffectPlan {
        MDIEffectPlan::none()
    }
    fn get_window_drag_effect(&self, _window: &MDIWindow) -> MDIEffectPlan {
        MDIEffectPlan::none()
    }
    fn get_window_drag_end_effect(&self, _window: &MDIWindow) -> MDIEffectPlan {
        MDIEffectPlan::none()
    }
    fn get_window_resize_start_effect(&self, _window: &MDIWindow) -> MDIEffectPlan {
        MDIEffectPlan::none()
    }
    fn get_window_resize_effect(&self, _window: &MDIWindow) -> MDIEffectPlan {
        MDIEffectPlan::none()
    }
    fn get_window_resize_end_effect(&self, _window: &MDIWindow) -> MDIEffectPlan {
        MDIEffectPlan::none()
    }
    fn get_tile_effect(&self, items: Vec<MDIGroupEffectItem>) -> Vec<MDIGroupEffectItem> {
        items
    }
    fn get_cascade_effect(&self, items: Vec<MDIGroupEffectItem>) -> Vec<MDIGroupEffectItem> {
        items
    }
    fn re_tile_min_windows_effect(
        &self,
        _window: &MDIWindow,
        move_to: (f32, f32),
    ) -> MDIEffectPlan {
        MDIEffectPlan::move_to(move_to.0, move_to.1, self.duration())
    }
}

/// 默认效果描述符（无动画或由调用方按 duration 插值）。
#[derive(Clone, Debug, PartialEq)]
pub struct MDIEffectsDescriptorBase {
    pub name: String,
    pub duration: f32,
}

impl MDIEffectsDescriptorBase {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), duration: 10.0 }
    }
    pub fn with_duration(mut self, duration: f32) -> Self {
        self.duration = duration;
        self
    }
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl Default for MDIEffectsDescriptorBase {
    fn default() -> Self {
        Self::new("")
    }
}

impl IMDIEffectsDescriptor for MDIEffectsDescriptorBase {
    fn name(&self) -> &str {
        &self.name
    }
    fn duration(&self) -> f32 {
        self.duration
    }
}