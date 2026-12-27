//! mx.core：UIComponent / Container / Application。

pub mod application;
pub mod container;
pub mod uicomponent;

pub use application::Application;
pub use container::{box_layout, box_measure, Container};
pub use uicomponent::{padding, style_bool, style_f32, UIComponent};
