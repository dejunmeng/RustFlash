//! `NotePlayer2.as` 的 Rust 移植：基于单一循环采样与步进音高的音符合成。
//!
//! 保留原版包络公式、循环点相位修正与 `interpolatedSample` 的 100000 缩放。
//! 原版反编译中的两处重复自增/自减（`fraction - 1`、`samplesRemaining - 1`
//! 后再比较）为伪影，这里按语义实现为 `fraction -= 1` 与先判断后递减。

use crate::sound::ScratchSoundPlayer;
use std::ops::{Deref, DerefMut};

#[derive(Clone, Debug)]
pub struct NotePlayer2 {
    pub base: ScratchSoundPlayer,
    pub original_pitch: f64,
    pub index: f64,
    pub samples_remaining: i32,
    pub is_looped: bool,
    pub loop_point: i32,
    pub loop_length: f64,
    pub envelope_value: f64,
    pub samples_since_start: i32,
    pub attack_end: i32,
    pub attack_rate: f64,
    pub hold_end: i32,
    pub decay_rate: f64,
}

impl Deref for NotePlayer2 {
    type Target = ScratchSoundPlayer;
    fn deref(&self) -> &Self::Target {
        &self.base
    }
}
impl DerefMut for NotePlayer2 {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.base
    }
}

impl NotePlayer2 {
    /// 对应 `new NotePlayer2(soundData, originalPitch, loopStart=-1, loopEnd=-1, env=null)`。
    pub fn new(
        sound_data: Option<Vec<u8>>,
        original_pitch: f64,
        loop_start: i32,
        loop_end: i32,
        env: Option<[f64; 3]>,
    ) -> Self {
        // 采样资源缺失（None）时用空字节数组占位，但保留循环表元数据：
        // 若声明了循环区间且大于区间终点，把 end_offset 拉到 loop_end 以便
        // is_looped/loop_length 仍按表计算（实际播出的样本为静音）。
        let missing = sound_data.is_none();
        let data = sound_data.unwrap_or_default();
        let mut base = ScratchSoundPlayer::new(None);
        base.mode = crate::sound::SampleMode::Zero;
        base.start_offset = 0;
        base.end_offset = (data.len() / 2) as i32;
        base.step_size = 0.5;
        base.sound_data = Some(data);
        base.start_offset = 0;
        let mut np = Self {
            base,
            original_pitch,
            index: 0.0,
            samples_remaining: 0,
            is_looped: false,
            loop_point: 0,
            loop_length: 0.0,
            envelope_value: 1.0,
            samples_since_start: 0,
            attack_end: 0,
            attack_rate: 0.0,
            hold_end: 0,
            decay_rate: 1.0,
        };
        if missing && loop_start >= 0 && loop_end > loop_start {
            np.base.end_offset = loop_end;
        }
        let end_offset = np.base.end_offset;
        if loop_start >= 0 && loop_start < end_offset {
            np.is_looped = true;
            np.loop_point = loop_start;
            if loop_end > 0 && loop_end <= end_offset {
                np.base.end_offset = loop_end;
            }
            np.loop_length = (np.base.end_offset - np.loop_point) as f64;
            let one_cycle = 22050.0 / np.original_pitch;
            let cycles = (np.loop_length / one_cycle).round();
            np.original_pitch = 22050.0 / (np.loop_length / cycles);
        }
        if let Some(env) = env {
            np.attack_end = (env[0] * 44.1) as i32;
            if np.attack_end > 0 {
                np.attack_rate = 33000f64.powf(1.0 / np.attack_end as f64);
            }
            np.hold_end = np.attack_end + (env[1] * 44.1) as i32;
            let decay_count = (env[2] * 44100.0) as i32;
            np.decay_rate = if decay_count == 0 {
                1.0
            } else {
                33000f64.powf(-1.0 / decay_count as f64)
            };
        }
        np
    }

    /// 对应 `setNoteAndDuration(note, duration)`。
    pub fn set_note_and_duration(&mut self, note: f64, duration: f64) {
        let note = note.max(0.0).min(127.0);
        let freq = 440.0 * 2f64.powf((note - 69.0) / 12.0);
        self.base.step_size = freq / (2.0 * self.original_pitch);
        self.set_duration(duration);
    }

    /// 对应 `setDuration(beats)`（原版 duration 单位为秒）。
    pub fn set_duration(&mut self, duration: f64) {
        self.samples_since_start = 0;
        self.samples_remaining = (44100.0 * duration) as i32;
        if !self.is_looped {
            let max = self.base.end_offset as f64 / self.base.step_size;
            self.samples_remaining = (self.samples_remaining as f64).min(max) as i32;
        }
        self.envelope_value = if self.attack_end > 0 { 1.0 / 33000.0 } else { 1.0 };
    }

    /// 对应 `interpolatedSample`。
    pub fn interpolated_sample(&mut self) -> f64 {
        if self.samples_remaining <= 0 {
            self.base.note_finished();
            return 0.0;
        }
        self.samples_remaining -= 1;
        self.index += self.base.step_size;
        while self.index >= self.base.end_offset as f64 {
            if !self.is_looped {
                return 0.0;
            }
            self.index -= self.loop_length;
        }
        let i = self.index as i32;
        let frac = self.index - i as f64;
        let s0 = self.raw_sample(i) as f64;
        let s1 = self.raw_sample(i + 1) as f64;
        let mut value = (s0 + frac * (s1 - s0)) / 100000.0;
        if self.samples_remaining < 1000 {
            value *= self.samples_remaining as f64 / 1000.0;
        }
        self.update_envelope();
        self.envelope_value * self.base.volume * value
    }

    fn raw_sample(&self, mut pos: i32) -> i32 {
        if pos >= self.base.end_offset {
            if self.is_looped {
                pos = self.loop_point;
            } else {
                return 0;
            }
        }
        if pos < 0 {
            return 0;
        }
        let idx = 2 * pos;
        let lo = self
            .base
            .sound_data
            .as_ref()
            .and_then(|d| d.get(idx as usize))
            .map(|&b| b as i32)
            .unwrap_or(0);
        let hi = self
            .base
            .sound_data
            .as_ref()
            .and_then(|d| d.get(idx as usize + 1))
            .map(|&b| b as i32)
            .unwrap_or(0);
        let value = (hi << 8) + lo;
        if value <= 32767 {
            value
        } else {
            value - 65536
        }
    }

    fn update_envelope(&mut self) {
        self.samples_since_start += 1;
        if self.samples_since_start < self.attack_end {
            self.envelope_value *= self.attack_rate;
        } else if self.samples_since_start == self.attack_end {
            self.envelope_value = 1.0;
        } else if self.samples_since_start > self.hold_end && self.decay_rate < 1.0 {
            self.envelope_value *= self.decay_rate;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm_bytes(samples: &[i16]) -> Vec<u8> {
        let mut out = Vec::new();
        for &s in samples {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    #[test]
    fn loop_pitch_correction_and_envelope_params() {
        // 循环长度 100 样本，原始音高 440：oneCycle=50.1 -> cycles=2 -> 修正为 22050/(100/2)=441
        let data = pcm_bytes(&vec![1000; 200]);
        let np = NotePlayer2::new(Some(data), 440.0, 10, 110, Some([1.0, 2.0, 3.0]));
        assert!(np.is_looped);
        assert_eq!(np.loop_point, 10);
        assert_eq!(np.base.end_offset, 110);
        assert_eq!(np.loop_length, 100.0);
        assert!((np.original_pitch - 441.0).abs() < 1e-9);
        // attackEnd = int(1*44.1)=44；holdEnd = 44 + int(2*44.1)=44+88=132
        assert_eq!(np.attack_end, 44);
        assert_eq!(np.hold_end, 132);
        // decayCount = int(3*44100)=132300; decayRate <1
        assert!(np.decay_rate < 1.0 && np.decay_rate > 0.0);
        assert!((np.attack_rate - 33000f64.powf(1.0 / 44.0)).abs() < 1e-12);
    }

    #[test]
    fn note_step_size_and_sample_countdown() {
        let data = pcm_bytes(&[10000, 10000, 10000, 10000]);
        let mut np = NotePlayer2::new(Some(data), 440.0, -1, -1, None);
        np.set_note_and_duration(69.0, 1.0); // A4=440Hz -> step=440/(2*440)=0.5
        assert!((np.base.step_size - 0.5).abs() < 1e-12);
        // 非循环时 duration 受 end_offset/step 限制 => min(44100, 4/0.5=8)=8
        assert_eq!(np.samples_remaining, 8);
        // 每次产生样本并递减；之后 remaining<1000 时尾音淡出
        let s0 = np.interpolated_sample();
        assert_eq!(np.samples_remaining, 7);
        // raw samples [10000], /100000 * 7/1000 = 0.0007
        assert!((s0 - 0.0007).abs() < 1e-9);
        for _ in 0..7 {
            let _ = np.interpolated_sample();
        }
        assert_eq!(np.samples_remaining, 0);
        // 下一次 noteFinished 返回 0
        assert_eq!(np.interpolated_sample(), 0.0);
        assert_eq!(np.base.byte_position, np.base.end_offset);
        // 音高上下限
        np.set_note_and_duration(200.0, 0.0);
        assert!((np.base.step_size - freq_127() / (2.0 * 440.0)).abs() < 1e-9);
    }

    fn freq_127() -> f64 {
        440.0 * 2f64.powf((127.0 - 69.0) / 12.0)
    }

    #[test]
    fn env_attack_hold_decay_curve() {
        // env=[1,0,0] quarter-second attack (44 samples) then immediate hold
        let data = pcm_bytes(&vec![10000; 1000]);
        let mut np = NotePlayer2::new(Some(data), 440.0, -1, -1, Some([1.0, 0.0, 0.0]));
        np.set_note_and_duration(69.0, 1.0); // step 0.5, non-looped
        let initial = np.envelope_value;
        assert!((initial - 1.0 / 33000.0).abs() < 1e-12);
        // 第一次 updateEnvelope samplesSinceStart=1 <44 -> 乘以 attackRate
        let _ = np.interpolated_sample();
        assert!((np.envelope_value - initial * np.attack_rate).abs() < 1e-12);
        // 推进到第 44 个样本：应精确变为 1
        np.samples_since_start = 43;
        np.envelope_value = initial;
        np.samples_remaining = 1000;
        np.index = 0.0;
        let _ = np.interpolated_sample();
        assert_eq!(np.samples_since_start, 44);
        assert_eq!(np.envelope_value, 1.0);
    }
}
