//! flexlib.mdi：MDI 事件/效果描述符与容器占位类型。

pub mod containers;
pub mod effect_classes;
pub mod effects;
pub mod effects_lib;
pub mod events;
pub mod graphics_util;
pub mod manager;

pub use containers::{
    MDICanvas, MDIResizeHandle, MDIWindow, MDIWindowControlsContainer, MDIWindowHit,
    MDIWindowState, WINDOW_CONTROLS_WIDTH, WINDOW_TITLE_HEIGHT,
};
pub use effects::{IMDIEffectsDescriptor, MDIEffectsDescriptorBase, MDIEffectPlan, RetileWhen};
pub use effect_classes::MDIGroupEffectItem;
pub use effects_lib::{MDILinearEffects, MDIRelationalEffects, MDIVistaEffects};
pub use graphics_util::{
    dash_line_segments, draw_dashed_line, draw_dashed_poly_line, DashSegment, DashState,
    GraphicsUtil,
};
pub use manager::{MDIDragSession, MDIManager};
pub use events::{MDIEffectEvent, MDIManagerEvent, MDIWindowEvent};

/// 对应 flexlib.mdi.effects.effectsLib 路径的别名模块（MXML/类型映射用）。
pub mod effectsLib {
    pub use super::effect_classes::MDIGroupEffectItem;
    pub use super::effects_lib::{MDILinearEffects, MDIRelationalEffects, MDIVistaEffects};
}

pub mod effectClasses {
    pub use super::effect_classes::MDIGroupEffectItem;
}
