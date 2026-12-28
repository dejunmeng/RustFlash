//! `ScratchSoundPlayer.as` 的 Rust 移植：按 44100Hz 输出节拍对原始采样做线性插值。
//!
//! 支持未压缩 8/16-bit 与 IMA-ADPCM（format 17）。无 Flash `SoundChannel`，
//! 播放状态用 `playing` 与静态活动列表模拟；`writeSampleData` 的 230ms
//! 缓冲超时判断由宿主调用 [`ScratchSoundPlayer::tick_timeout`] 近似。

use crate::scratch::sound::{parse_wav_info, ScratchSound};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;

const INDEX_TABLE: [i32; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];
const STEP_TABLE: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408,
    449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066,
    2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630,
    9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794,
    32767,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleMode {
    Sample16,
    Sample8,
    Adpcm,
    /// `NotePlayer2` 构造时把 `getSample` 替换为恒 0（插值被覆写）。
    Zero,
}

#[derive(Clone, Debug)]
struct ActiveSound {
    id: u64,
    key: Option<String>,
}

thread_local! {
    static NEXT_PLAYER_ID: Cell<u64> = const { Cell::new(1) };
    static ACTIVE_SOUNDS: RefCell<Vec<ActiveSound>> = const { RefCell::new(Vec::new()) };
    static CANCELLED_SOUNDS: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
}

fn next_player_id() -> u64 {
    NEXT_PLAYER_ID.with(|c| {
        let id = c.get();
        c.set(id + 1);
        id
    })
}

fn sound_key(sound: &Option<ScratchSound>) -> Option<String> {
    sound
        .as_ref()
        .map(|s| s.md5.clone().unwrap_or_else(|| format!("{}#{}", s.sound_name, s.sound_id)))
}

#[derive(Clone, Debug)]
pub struct ScratchSoundPlayer {
    pub scratch_sound: Option<ScratchSound>,
    pub sound_data: Option<Vec<u8>>,
    pub start_offset: i32,
    pub end_offset: i32,
    pub step_size: f64,
    pub adpcm_block_size: i32,
    pub byte_position: i32,
    pub playing: bool,
    pub client_volume: Option<f64>,
    pub volume: f64,
    pub last_client_volume: Option<f64>,
    pub mode: SampleMode,
    pub fraction: f64,
    pub this_sample: i32,
    pub next_sample: i32,
    pub sample: i32,
    pub index: i32,
    pub last_byte: i32,
    pub player_id: u64,
    /// 对应 `lastBufferTime`：播放越过末尾后首个缓冲的时间戳（ms）。
    pub last_buffer_time: f64,
}

impl Default for ScratchSoundPlayer {
    fn default() -> Self {
        Self::new(None)
    }
}

impl ScratchSoundPlayer {
    /// 对应 `new ScratchSoundPlayer(wavData)`；传入 `None` 供子类使用。
    pub fn new(wav_data: Option<&[u8]>) -> Self {
        let mut p = Self {
            scratch_sound: None,
            sound_data: None,
            start_offset: 0,
            end_offset: 0,
            step_size: 0.0,
            adpcm_block_size: 0,
            byte_position: 0,
            playing: false,
            client_volume: None,
            volume: 1.0,
            last_client_volume: None,
            mode: SampleMode::Sample16,
            fraction: 0.0,
            this_sample: 0,
            next_sample: 0,
            sample: 0,
            index: 0,
            last_byte: -1,
            player_id: 0,
            last_buffer_time: 0.0,
        };
        if let Some(data) = wav_data {
            p.sound_data = Some(data.to_vec());
            if let Some(info) = parse_wav_info(data) {
                p.start_offset = info.sample_data_start as i32;
                p.end_offset = p.start_offset + info.sample_data_size as i32;
                p.step_size = info.samples_per_second as f64 / 44100.0;
                if info.encoding == 17 {
                    p.adpcm_block_size = info.adpcm_block_size;
                    p.mode = SampleMode::Adpcm;
                } else if info.bits_per_sample == 8 {
                    p.mode = SampleMode::Sample8;
                } else if info.bits_per_sample == 16 {
                    p.mode = SampleMode::Sample16;
                }
            }
        }
        p
    }

    pub fn at_end(&self) -> bool {
        if !self.playing {
            return true;
        }
        self.player_id != 0
            && CANCELLED_SOUNDS.with(|c| c.borrow().contains(&self.player_id))
    }

    pub fn stop_playing(&mut self) {
        if self.playing {
            self.playing = false;
        }
        if self.player_id != 0 {
            let id = self.player_id;
            ACTIVE_SOUNDS.with(|a| a.borrow_mut().retain(|s| s.id != id));
            CANCELLED_SOUNDS.with(|c| {
                c.borrow_mut().remove(&id);
            });
        }
    }

    pub fn start_playing(&mut self) {
        self.stop_if_already_playing();
        self.player_id = next_player_id();
        let id = self.player_id;
        let key = sound_key(&self.scratch_sound);
        ACTIVE_SOUNDS.with(|a| a.borrow_mut().push(ActiveSound { id, key }));
        CANCELLED_SOUNDS.with(|c| {
            c.borrow_mut().remove(&id);
        });
        self.byte_position = self.start_offset;
        self.next_sample = self.get_sample();
        self.playing = true;
        self.last_buffer_time = 0.0;
    }

    pub fn stop_if_already_playing(&mut self) {
        let Some(key) = sound_key(&self.scratch_sound) else {
            return;
        };
        let cancelled: Vec<u64> = ACTIVE_SOUNDS.with(|a| {
            let mut active = a.borrow_mut();
            let mut matched = Vec::new();
            active.retain(|s| {
                if s.key.as_deref() == Some(key.as_str()) {
                    matched.push(s.id);
                    false
                } else {
                    true
                }
            });
            matched
        });
        if !cancelled.is_empty() {
            let active = ACTIVE_SOUNDS.with(|a| a.borrow().iter().map(|s| s.id).collect::<Vec<_>>());
            ACTIVE_SOUNDS.with(|a| {
                let active_ref = &mut *a.borrow_mut();
                active_ref.retain(|s| active.contains(&s.id));
            });
            CANCELLED_SOUNDS.with(|c| {
                let mut set = c.borrow_mut();
                for id in cancelled {
                    set.insert(id);
                }
            });
        }
    }

    pub fn note_finished(&mut self) {
        self.byte_position = self.end_offset;
    }

    /// 对应 `interpolatedSample`。
    pub fn interpolated_sample(&mut self) -> f64 {
        self.fraction += self.step_size;
        while self.fraction >= 1.0 {
            self.this_sample = self.next_sample;
            self.next_sample = self.get_sample();
            // 反编译显示为 `(this.fraction - 1);` 伪影，语义为 fraction -= 1
            self.fraction -= 1.0;
        }
        let value = if self.fraction == 0.0 {
            self.this_sample as f64
        } else {
            self.this_sample as f64
                + self.fraction * (self.next_sample - self.this_sample) as f64
        };
        self.volume * value / 32768.0
    }

    /// 生成 `frames` 组立体声帧（对应 `writeSampleData` 每次写 4096 帧）。
    pub fn render_frames(&mut self, frames: usize) -> Vec<(f32, f32)> {
        let mut out = Vec::with_capacity(frames);
        for _ in 0..frames {
            let s = self.interpolated_sample() as f32;
            out.push((s, s));
        }
        out
    }

    /// 对应 `writeSampleData` 的 230ms 超时停播判断；`now_ms` 为 `getTimer()`。
    /// 返回 true 表示仍在播放。
    pub fn tick_timeout(&mut self, now_ms: f64) -> bool {
        if self.last_buffer_time != 0.0 && now_ms - self.last_buffer_time > 230.0 {
            self.stop_playing();
            return false;
        }
        if self.byte_position >= self.end_offset && self.last_buffer_time == 0.0 {
            self.last_buffer_time = now_ms;
        }
        true
    }

    pub fn get_sample(&mut self) -> i32 {
        match self.mode {
            SampleMode::Sample16 => self.get_sample_16(),
            SampleMode::Sample8 => self.get_sample_8(),
            SampleMode::Adpcm => self.get_sample_adpcm(),
            SampleMode::Zero => 0,
        }
    }

    fn byte_at(&self, pos: i32) -> i32 {
        if pos < 0 {
            return 0;
        }
        self.sound_data
            .as_ref()
            .and_then(|d| d.get(pos as usize))
            .map(|&b| b as i32)
            .unwrap_or(0)
    }

    fn get_sample_16(&mut self) -> i32 {
        let mut value = 0;
        if self.byte_position <= self.end_offset - 2 {
            let lo = self.byte_at(self.byte_position);
            let hi = self.byte_at(self.byte_position + 1);
            value = (hi << 8) + lo;
            if value > 32767 {
                value -= 65536;
            }
            self.byte_position += 2;
        } else {
            self.byte_position = self.end_offset;
        }
        value
    }

    fn get_sample_8(&mut self) -> i32 {
        if self.byte_position >= self.end_offset {
            return 0;
        }
        // 反编译的重复自增为伪影；语义为读取当前字节后前进 1
        let b = self.byte_at(self.byte_position);
        self.byte_position += 1;
        (b - 128) << 8
    }

    fn get_sample_adpcm(&mut self) -> i32 {
        if self.adpcm_block_size > 0
            && (self.byte_position - self.start_offset) % self.adpcm_block_size == 0
            && self.last_byte < 0
        {
            if self.byte_position > self.end_offset - 4 {
                return 0;
            }
            self.sample = (self.byte_at(self.byte_position + 1) << 8)
                + self.byte_at(self.byte_position);
            if self.sample > 32767 {
                self.sample -= 65536;
            }
            self.index = self.byte_at(self.byte_position + 2);
            self.byte_position += 4;
            if self.index > 88 {
                self.index = 88;
            }
            self.last_byte = -1;
            return self.sample;
        }
        let nibble;
        if self.last_byte < 0 {
            if self.byte_position >= self.end_offset {
                return 0;
            }
            self.last_byte = self.byte_at(self.byte_position);
            self.byte_position += 1;
            nibble = self.last_byte & 15;
        } else {
            nibble = (self.last_byte >> 4) & 15;
            self.last_byte = -1;
        }
        let step = STEP_TABLE[self.index.clamp(0, 88) as usize];
        let mut delta = 0;
        if nibble & 4 != 0 {
            delta += step;
        }
        if nibble & 2 != 0 {
            delta += step >> 1;
        }
        if nibble & 1 != 0 {
            delta += step >> 2;
        }
        delta += step >> 3;
        self.index += INDEX_TABLE[nibble as usize];
        if self.index > 88 {
            self.index = 88;
        }
        if self.index < 0 {
            self.index = 0;
        }
        self.sample += if nibble & 8 != 0 { -delta } else { delta };
        if self.sample > 32767 {
            self.sample = 32767;
        }
        if self.sample < -32768 {
            self.sample = -32768;
        }
        self.sample
    }

    pub fn update_volume(&mut self) {
        let Some(client_volume) = self.client_volume else {
            self.volume = 1.0;
            return;
        };
        if self.last_client_volume == Some(client_volume) {
            return;
        }
        self.volume = (client_volume / 100.0).max(0.0).min(1.0);
        self.last_client_volume = Some(client_volume);
    }

    pub fn active_sound_count() -> usize {
        ACTIVE_SOUNDS.with(|a| a.borrow().len())
    }

    pub fn stop_all_sounds() {
        let ids: Vec<u64> = ACTIVE_SOUNDS.with(|a| {
            let mut active = a.borrow_mut();
            let ids = active.iter().map(|s| s.id).collect();
            active.clear();
            ids
        });
        CANCELLED_SOUNDS.with(|c| {
            let mut set = c.borrow_mut();
            for id in ids {
                set.insert(id);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::sound::ScratchSound;

    #[test]
    fn pcm16_interpolation_and_volume() {
        // 通过 ScratchSound::save_edits 生成 16-bit 单声道 WAV
        let mut ss = ScratchSound::new("s", None);
        ss.save_edits(&[0, 32767, -32768, 1000], 22050);
        let data = ss.sound_data.clone().unwrap();
        let mut p = ScratchSoundPlayer::new(Some(&data));
        assert_eq!(p.mode, SampleMode::Sample16);
        assert_eq!(p.start_offset, 44);
        assert_eq!(p.end_offset, 44 + 8);
        assert!((p.step_size - 0.5).abs() < 1e-12);
        p.byte_position = p.start_offset;
        p.next_sample = p.get_sample();
        // step 0.5：interpolatedSample 首先 fraction=0.5 -> 在 this=0（初值0）与 next=0 之间?
        // 初始 thisSample 为 0，nextSample=0；fraction=0.5 返回 0.5*(0-0)=0
        p.this_sample = 0;
        p.next_sample = 32767;
        p.fraction = 0.25;
        p.step_size = 0.25;
        assert!((p.interpolated_sample() - (0.5 * 32767.0 / 32768.0)).abs() < 1e-9);
        // 再前进 0.25 -> fraction=0.75? Wait fraction 0.5+0.25=0.75 -> 0.75*(next-this)
        p.this_sample = 0;
        p.next_sample = 32767;
        p.fraction = 0.5;
        p.step_size = 0.25;
        assert!((p.interpolated_sample() - (0.75 * 32767.0 / 32768.0)).abs() < 1e-9);
        // 跨越 fraction>=1 时滚动到下一个样本
        p.this_sample = 0;
        p.next_sample = 32767;
        p.fraction = 0.9;
        p.step_size = 0.2;
        // 将读指针移到第 3 个样本 -32768（start+4）
        p.byte_position = p.start_offset + 4;
        // get_sample 读取 -32768，next_sample 替换；fraction 变 0.1 -> this=32767, next=-32768
        let out = p.interpolated_sample();
        assert_eq!(p.this_sample, 32767);
        assert_eq!(p.next_sample, -32768);
        let expected = (0.1 * (-32768.0 - 32767.0) + 32767.0) / 32768.0;
        assert!((out - expected).abs() < 1e-5);
        // 音量
        p.client_volume = Some(50.0);
        p.update_volume();
        assert!((p.volume - 0.5).abs() < 1e-12);
        p.client_volume = Some(150.0);
        p.update_volume();
        assert_eq!(p.volume, 1.0);
        p.client_volume = Some(-5.0);
        p.update_volume();
        assert_eq!(p.volume, 0.0);
    }

    #[test]
    fn pcm8_and_adpcm_decode() {
        // 8-bit WAV 手工构造：data [0, 128, 255]
        let data = make_wav_raw(1, 1, 22050, 8, &[0u8, 128, 255]);
        let mut p = ScratchSoundPlayer::new(Some(&data));
        assert_eq!(p.mode, SampleMode::Sample8);
        p.byte_position = p.start_offset;
        p.end_offset = p.start_offset + 3;
        assert_eq!(p.get_sample(), -128 << 8);
        assert_eq!(p.get_sample(), 0);
        assert_eq!(p.get_sample(), 127 << 8);
        assert_eq!(p.get_sample(), 0);
        // IMA-ADPCM 块：初始 sample=1000, index=0，随后 nibble 0x7 为正最大增量
        // 构造 encoding=17 fmt 扩展字段与 fact 块
        let mut block = Vec::new();
        block.extend_from_slice(&1000i16.to_le_bytes());
        block.push(0);
        block.push(0);
        block.push(0x7f); // 两个 nibble: 0xf(-), 0x7(+)
        block.extend_from_slice(&[0u8; 4]);
        let adpcm_wav = build_adpcm_wav(22050, 4, 10, &block);
        let mut a = ScratchSoundPlayer::new(Some(&adpcm_wav));
        assert_eq!(a.mode, SampleMode::Adpcm);
        assert_eq!(a.adpcm_block_size, 4);
        // 原版 startPlaying 才把 bytePosition 重置到 startOffset
        a.byte_position = a.start_offset;
        assert_eq!(a.get_sample(), 1000);
        let _ = a.get_sample(); // 低 nibble 0xf
        let _ = a.get_sample(); // 高 nibble 0x7
    }

    fn make_wav_raw(channels: u16, _enc: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
        let block_align = channels * bits / 8;
        let byte_rate = rate * block_align as u32;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    fn build_adpcm_wav(rate: u32, block_size: u16, sample_count: u32, data: &[u8]) -> Vec<u8> {
        // WAVFile 解析 fmt 偏移 18 的 samplesPerBlock 并换算
        // adpcmBlockSize = (samplesPerBlock - 1)/2 + 4
        let samples_per_block = 2 * (block_size - 4) + 1;
        let mut fmt = Vec::new();
        fmt.extend_from_slice(&17u16.to_le_bytes());
        fmt.extend_from_slice(&1u16.to_le_bytes());
        fmt.extend_from_slice(&rate.to_le_bytes());
        fmt.extend_from_slice(&(rate * 1).to_le_bytes());
        fmt.extend_from_slice(&block_size.to_le_bytes()); // block align
        fmt.extend_from_slice(&4u16.to_le_bytes()); // bits per sample
        fmt.extend_from_slice(&2u16.to_le_bytes()); // cbSize
        fmt.extend_from_slice(&samples_per_block.to_le_bytes());
        let mut fact = Vec::new();
        fact.extend_from_slice(&sample_count.to_le_bytes());
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        let riff_size = 4 + (8 + fmt.len()) + (8 + fact.len()) + (8 + data.len());
        out.extend_from_slice(&(riff_size as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
        out.extend_from_slice(&fmt);
        out.extend_from_slice(b"fact");
        out.extend_from_slice(&(fact.len() as u32).to_le_bytes());
        out.extend_from_slice(&fact);
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn active_sounds_and_stop_matching_sound() {
        let mut ss = ScratchSound::new("same", None);
        ss.save_edits(&[1; 10], 22050);
        let wav = ss.sound_data.clone().unwrap();
        let mut a = ScratchSoundPlayer::new(Some(&wav));
        a.scratch_sound = Some(ss.clone());
        let mut b = ScratchSoundPlayer::new(Some(&wav));
        b.scratch_sound = Some(ss.clone());
        a.start_playing();
        b.start_playing();
        assert_eq!(ScratchSoundPlayer::active_sound_count(), 1);
        assert!(a.at_end()); // a 已被同声音的 b 停止（等价于 soundChannel == null）
        assert!(!b.at_end());
        b.stop_playing();
        assert!(b.at_end());
        assert_eq!(ScratchSoundPlayer::active_sound_count(), 0);
        // stop_all_sounds 使活动播放器 at_end
        a.start_playing();
        ScratchSoundPlayer::stop_all_sounds();
        assert!(a.at_end());
        assert_eq!(ScratchSoundPlayer::active_sound_count(), 0);
        // 超时逻辑
        let mut c = ScratchSoundPlayer::new(Some(&wav));
        c.start_playing();
        c.byte_position = c.end_offset;
        assert!(c.tick_timeout(100.0));
        assert!(c.last_buffer_time == 100.0);
        assert!(!c.tick_timeout(400.0));
        assert!(c.at_end());
    }
}
