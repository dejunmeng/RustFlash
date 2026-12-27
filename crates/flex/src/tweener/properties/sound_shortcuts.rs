//! `caurina.transitions.properties.SoundShortcuts`：音量/声像模型。
//! 特殊属性 `soundVolume` / `soundPan` 读写目标的 `SoundTransform`。

use super::super::tween::TweenTarget;
use super::super::tweener::Tweener as Engine;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SoundTransform {
    pub volume: f64,
    pub pan: f64,
}

impl SoundTransform {
    pub fn new() -> Self {
        Self {
            volume: 1.0,
            pan: 0.0,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SoundState {
    pub transform: SoundTransform,
}

impl SoundState {
    pub fn new() -> Self {
        Self {
            transform: SoundTransform::new(),
        }
    }
}

impl TweenTarget for SoundState {
    fn get_property(&self, name: &str) -> Option<f64> {
        Some(match name {
            "soundVolume" => self.transform.volume,
            "soundPan" => self.transform.pan,
            _ => return None,
        })
    }
    fn set_property(&mut self, name: &str, value: f64) {
        match name {
            "soundVolume" => self.transform.volume = value,
            "soundPan" => self.transform.pan = value,
            _ => {}
        }
    }
}

pub fn init(engine: &mut Engine) {
    engine.register_special_property(
        "soundVolume",
        |target| target.get_property("soundVolume"),
        |target, value| {
            target.set_property("soundVolume", value);
        },
        Vec::new(),
    );
    engine.register_special_property(
        "soundPan",
        |target| target.get_property("soundPan"),
        |target, value| {
            target.set_property("soundPan", value);
        },
        Vec::new(),
    );
}