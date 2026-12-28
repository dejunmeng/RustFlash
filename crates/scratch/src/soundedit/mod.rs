//! `soundedit/` 目录的 Rust 移植（声音编辑器的波形视图、电平表与总容器）。

pub mod sound_editor;
pub mod sound_level_meter;
pub mod waveform_view;

pub use sound_editor::{
    SoundEditAction, SoundEditor, SoundEffectAction, SoundIndicator, SoundMenuAction,
    SoundMenuEntry,
};
pub use sound_level_meter::SoundLevelMeter;
pub use waveform_view::{SelectMode, WaveformView};
