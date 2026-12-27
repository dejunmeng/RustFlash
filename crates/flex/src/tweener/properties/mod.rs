//! `caurina.transitions.properties`：属性快捷方式
//! （颜色 / 显示 / 文本 / 声音 / 滤镜 / 曲线修改器）与 `AuxFunctions`。

pub mod aux_functions;
pub mod color_shortcuts;
pub mod curve_modifiers;
pub mod display_shortcuts;
pub mod filter_shortcuts;
pub mod sound_shortcuts;
pub mod text_shortcuts;

pub use aux_functions::{concat_objects, get_object_length, number_to_b, number_to_g, number_to_r};
pub use color_shortcuts::{ColorTransform, ColoredObject};
pub use curve_modifiers::{cubic_bezier, quadratic_bezier, BezierModifier, Point};
pub use display_shortcuts::{DisplayState, ScrollRect};
pub use filter_shortcuts::{FilterKind, FilterTarget};
pub use sound_shortcuts::{SoundState, SoundTransform};
pub use text_shortcuts::{TextFormat, TextState};

/// 向引擎注册全部属性快捷方式（显示 / 颜色 / 文本 / 声音）。
pub fn init_all(engine: &mut super::Tweener) {
    display_shortcuts::init(engine);
    color_shortcuts::init(engine);
    text_shortcuts::init(engine);
    sound_shortcuts::init(engine);
}