//! `webcamui/` 目录的 Rust 移植（摄像头面板 UI 与颜色处理）。
//!
//! 无 Flash `Camera`/`Shader`/AGAL 运行时：摄像头取帧、RGB/HSL 阈值像素着色器
//! 与 Canny 边缘检测以数据/CPU 近似模型移植，相关差异在各自模块标注。

pub mod camera_button;
pub mod check_box;
pub mod color_utils;
pub mod inspirit;
pub mod slider;
pub mod slider_event;
pub mod web_cam_pane;
pub mod web_cam_pane_rgb_threshold_filter;
pub mod web_cam_pane_state;

pub use camera_button::{CameraButton, CameraClickAction};
pub use check_box::CheckBox;
pub use color_utils::ColorUtils;
pub use slider::Slider;
pub use slider_event::{SliderEvent, UPDATE};
pub use web_cam_pane::{WebCamPane, WebCamState};
pub use web_cam_pane_state::WebCamPaneState;
