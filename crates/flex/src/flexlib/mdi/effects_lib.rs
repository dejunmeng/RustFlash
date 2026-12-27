//! flexlib.mdi.effects.effectsLib：内置效果描述符。
//!
//! - `MDIVistaEffects`（默认 150ms）：模糊进出 + 平行移动/缩放。
//! - `MDILinearEffects`：单维顺序动画，每步 100ms。
//! - `MDIRelationalEffects`：继承 Vista，最小化/还原时联动重排最小化窗口。

use crate::flexlib::containers::MDIWindow;
use crate::flexlib::mdi::effect_classes::MDIGroupEffectItem;
use crate::flexlib::mdi::effects::{IMDIEffectsDescriptor, MDIEffectPlan, RetileWhen};

/// Vista 风格效果（Legacy 默认 duration 150）。
#[derive(Clone, Debug, PartialEq)]
pub struct MDIVistaEffects {
    pub duration: f32,
}

impl MDIVistaEffects {
    pub fn name(&self) -> &str { "MDIVistaEffects" }
    pub fn new() -> Self {
        Self { duration: 150.0 }
    }
    pub fn with_duration(duration: f32) -> Self {
        Self { duration }
    }
}

impl Default for MDIVistaEffects {
    fn default() -> Self {
        Self::new()
    }
}

impl IMDIEffectsDescriptor for MDIVistaEffects {
    fn name(&self) -> &str {
        "MDIVistaEffects"
    }
    fn duration(&self) -> f32 {
        self.duration
    }
    fn get_window_add_effect(&self, _window: &MDIWindow) -> MDIEffectPlan {
        MDIEffectPlan::sequence(vec![
            MDIEffectPlan::blur(0.0, 10.0, self.duration),
            MDIEffectPlan::blur(10.0, 0.0, self.duration),
        ])
    }
    fn get_window_minimize_effect(
        &self,
        window: &MDIWindow,
        move_to: Option<(f32, f32)>,
    ) -> MDIEffectPlan {
        let mut children = vec![MDIEffectPlan::resize_to(
            Some(window.min_width),
            Some(window.minimize_height()),
            self.duration,
        )];
        if let Some((x, y)) = move_to {
            children.push(MDIEffectPlan::move_to(x, y, 150.0));
        }
        MDIEffectPlan::sequence(vec![MDIEffectPlan::parallel(children)])
    }
    fn get_window_restore_effect(
        &self,
        _window: &MDIWindow,
        restore_to: (f32, f32, f32, f32),
    ) -> MDIEffectPlan {
        MDIEffectPlan::parallel(vec![
            MDIEffectPlan::move_to(restore_to.0, restore_to.1, 150.0),
            MDIEffectPlan::resize_to(Some(restore_to.2), Some(restore_to.3), self.duration),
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
            MDIEffectPlan::move_to(0.0, 0.0, 300.0),
            MDIEffectPlan::resize_to(
                Some(container_width),
                Some((container_height - bottom_offset).max(0.0)),
                self.duration,
            ),
        ])
    }
    fn get_window_close_effect(&self, _window: &MDIWindow) -> MDIEffectPlan {
        MDIEffectPlan::blur(0.0, 10.0, self.duration)
    }
    fn get_tile_effect(&self, mut items: Vec<MDIGroupEffectItem>) -> Vec<MDIGroupEffectItem> {
        // Legacy：位置未对齐才移动，尺寸未对齐立即 setWindowSize。
        for item in &mut items {
            if !item.is_correct_size() {
                item.set_window_size();
            }
        }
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
        MDIEffectPlan::move_to(move_to.0, move_to.1, self.duration)
    }
}

/// 线性效果：每步只动一个维度（MoveY/MoveX/ResizeW/ResizeH），每步 100ms。
#[derive(Clone, Debug, PartialEq)]
pub struct MDILinearEffects {
    pub duration: f32,
}

impl MDILinearEffects {
    pub fn name(&self) -> &str { "MDILinearEffects" }
    pub fn new() -> Self {
        Self { duration: 10.0 }
    }
    pub const STEP_DURATION: f32 = 100.0;
}

impl Default for MDILinearEffects {
    fn default() -> Self {
        Self::new()
    }
}

impl IMDIEffectsDescriptor for MDILinearEffects {
    fn name(&self) -> &str {
        "MDILinearEffects"
    }
    fn duration(&self) -> f32 {
        self.duration
    }
    fn get_window_minimize_effect(
        &self,
        window: &MDIWindow,
        move_to: Option<(f32, f32)>,
    ) -> MDIEffectPlan {
        let d = Self::STEP_DURATION;
        let mut steps = vec![
            MDIEffectPlan::resize_to(Some(window.min_width), None, d),
            MDIEffectPlan::resize_to(None, Some(window.minimize_height()), d),
        ];
        if let Some((x, y)) = move_to {
            steps.push(MDIEffectPlan::move_to(x, 0.0, d));
            steps.push(MDIEffectPlan::move_to(0.0, y, d));
        }
        MDIEffectPlan::sequence(steps)
    }
    fn get_window_restore_effect(
        &self,
        _window: &MDIWindow,
        restore_to: (f32, f32, f32, f32),
    ) -> MDIEffectPlan {
        let d = Self::STEP_DURATION;
        MDIEffectPlan::sequence(vec![
            MDIEffectPlan::move_to(0.0, restore_to.1, d),
            MDIEffectPlan::move_to(restore_to.0, 0.0, d),
            MDIEffectPlan::resize_to(Some(restore_to.2), None, d),
            MDIEffectPlan::resize_to(None, Some(restore_to.3), d),
        ])
    }
    fn get_window_maximize_effect(
        &self,
        _window: &MDIWindow,
        container_width: f32,
        container_height: f32,
        bottom_offset: f32,
    ) -> MDIEffectPlan {
        let d = Self::STEP_DURATION;
        MDIEffectPlan::sequence(vec![
            MDIEffectPlan::move_to(0.0, 0.0, d),
            MDIEffectPlan::move_to(0.0, 0.0, d),
            MDIEffectPlan::resize_to(Some(container_width), None, d),
            MDIEffectPlan::resize_to(None, Some((container_height - bottom_offset).max(0.0)), d),
        ])
    }
    fn get_window_close_effect(&self, window: &MDIWindow) -> MDIEffectPlan {
        // Legacy：把 minWidth/minHeight 设为 1 后缩放到 1x1。
        let _ = window;
        MDIEffectPlan::resize_to(Some(1.0), Some(1.0), Self::STEP_DURATION)
    }
}

/// 关联效果：继承 Vista，窗口最小化/还原时联动重排最小化窗口。
#[derive(Clone, Debug, PartialEq)]
pub struct MDIRelationalEffects {
    pub vista: MDIVistaEffects,
}

impl MDIRelationalEffects {
    pub fn name(&self) -> &str { "MDIRelationalEffects" }
    pub fn new() -> Self {
        Self { vista: MDIVistaEffects::new() }
    }
    pub fn with_duration(duration: f32) -> Self {
        Self { vista: MDIVistaEffects::with_duration(duration) }
    }
    pub fn label(&self) -> &str {
        self.vista.name()
    }
}

impl Default for MDIRelationalEffects {
    fn default() -> Self {
        Self::new()
    }
}

impl IMDIEffectsDescriptor for MDIRelationalEffects {
    fn name(&self) -> &str {
        "MDIRelationalEffects"
    }
    fn duration(&self) -> f32 {
        self.vista.duration
    }
    fn get_window_add_effect(&self, window: &MDIWindow) -> MDIEffectPlan {
        IMDIEffectsDescriptor::get_window_add_effect(&self.vista, window)
    }
    fn get_window_minimize_effect(
        &self,
        window: &MDIWindow,
        move_to: Option<(f32, f32)>,
    ) -> MDIEffectPlan {
        MDIEffectPlan::Retile {
            inner: Box::new(IMDIEffectsDescriptor::get_window_minimize_effect(
                &self.vista, window, move_to,
            )),
            when: RetileWhen::End,
        }
    }
    fn get_window_restore_effect(
        &self,
        window: &MDIWindow,
        restore_to: (f32, f32, f32, f32),
    ) -> MDIEffectPlan {
        MDIEffectPlan::Retile {
            inner: Box::new(IMDIEffectsDescriptor::get_window_restore_effect(
                &self.vista, window, restore_to,
            )),
            when: RetileWhen::Start,
        }
    }
    fn get_window_maximize_effect(
        &self,
        window: &MDIWindow,
        container_width: f32,
        container_height: f32,
        bottom_offset: f32,
    ) -> MDIEffectPlan {
        IMDIEffectsDescriptor::get_window_maximize_effect(
            &self.vista,
            window,
            container_width,
            container_height,
            bottom_offset,
        )
    }
    fn get_window_close_effect(&self, window: &MDIWindow) -> MDIEffectPlan {
        IMDIEffectsDescriptor::get_window_close_effect(&self.vista, window)
    }
    fn get_tile_effect(&self, items: Vec<MDIGroupEffectItem>) -> Vec<MDIGroupEffectItem> {
        IMDIEffectsDescriptor::get_tile_effect(&self.vista, items)
    }
    fn get_cascade_effect(&self, items: Vec<MDIGroupEffectItem>) -> Vec<MDIGroupEffectItem> {
        IMDIEffectsDescriptor::get_cascade_effect(&self.vista, items)
    }
    fn re_tile_min_windows_effect(
        &self,
        window: &MDIWindow,
        move_to: (f32, f32),
    ) -> MDIEffectPlan {
        // Legacy：reTile 时把窗口置前（调用方负责），效果本身为 Move。
        IMDIEffectsDescriptor::re_tile_min_windows_effect(&self.vista, window, move_to)
    }
}