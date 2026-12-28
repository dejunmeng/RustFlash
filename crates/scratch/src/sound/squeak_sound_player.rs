//! `SqueakSoundPlayer.as` 的 Rust 移植：Squeak ADPCM 位流解码为 PCM 播放。
//!
//! 2/3/4/5-bit 差分编码、`nextBits` 位读取与预测器钳位与原版一致。

use crate::sound::ScratchSoundPlayer;

const STEP_SIZE_TABLE: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408,
    449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066,
    2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630,
    9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794,
    32767,
];

#[derive(Clone, Debug)]
pub struct SqueakSoundPlayer {
    pub base: ScratchSoundPlayer,
    pub bits_per_sample: i32,
    pub current_byte: i32,
    pub bit_position: i32,
    pub index_table: Vec<i32>,
    pub delta_sign_mask: i32,
    pub delta_value_mask: i32,
    pub delta_value_high_bit: i32,
    pub predicted: i32,
    pub index: i32,
}

impl SqueakSoundPlayer {
    /// 对应 `new SqueakSoundPlayer(byteArray, bitsPerSample, sampleRate)`。
    pub fn new(data: &[u8], bits_per_sample: i32, sample_rate: f64) -> Self {
        let mut base = ScratchSoundPlayer::new(None);
        base.mode = crate::sound::SampleMode::Zero;
        base.sound_data = Some(data.to_vec());
        base.step_size = sample_rate / 44100.0;
        base.start_offset = 0;
        base.end_offset = data.len() as i32;
        let index_table = match bits_per_sample {
            2 => vec![-1, 2],
            3 => vec![-1, -1, 2, 4],
            4 => vec![-1, -1, -1, -1, 2, 4, 6, 8],
            5 => vec![-1, -1, -1, -1, -1, -1, -1, -1, 1, 2, 4, 6, 8, 10, 13, 16],
            _ => Vec::new(),
        };
        let delta_sign_mask = 1 << (bits_per_sample - 1);
        Self {
            base,
            bits_per_sample,
            current_byte: 0,
            bit_position: 0,
            index_table,
            delta_sign_mask,
            delta_value_mask: delta_sign_mask - 1,
            delta_value_high_bit: delta_sign_mask >> 1,
            predicted: 0,
            index: 0,
        }
    }

    pub fn get_squeak_sample(&mut self) -> i32 {
        let len = self.base.sound_data.as_ref().map(|d| d.len()).unwrap_or(0) as i32;
        if self.base.byte_position >= len {
            return 0;
        }
        let code = self.next_bits();
        let mut step = STEP_SIZE_TABLE[self.index.clamp(0, 88) as usize];
        let mut delta = 0;
        let mut bit = self.delta_value_high_bit;
        while bit > 0 {
            if code & bit != 0 {
                delta += step;
            }
            step >>= 1;
            bit >>= 1;
        }
        delta += step;
        self.predicted += if code & self.delta_sign_mask != 0 {
            -delta
        } else {
            delta
        };
        let idx = (code & self.delta_value_mask) as usize;
        if let Some(&v) = self.index_table.get(idx) {
            self.index += v;
        }
        self.index = self.index.clamp(0, 88);
        self.predicted = self.predicted.clamp(-32768, 32767);
        self.predicted
    }

    fn next_bits(&mut self) -> i32 {
        let mut result = 0i32;
        let mut bits_left = self.bits_per_sample;
        loop {
            let shift = bits_left - self.bit_position;
            let part = if shift < 0 {
                self.current_byte >> (-shift)
            } else {
                self.current_byte << shift
            };
            result += part;
            if shift > 0 {
                bits_left -= self.bit_position;
                let len = self.base.sound_data.as_ref().map(|d| d.len()).unwrap_or(0) as i32;
                if self.base.byte_position < len {
                    self.current_byte = self
                        .base
                        .sound_data
                        .as_ref()
                        .and_then(|d| d.get(self.base.byte_position as usize))
                        .map(|&b| b as i32)
                        .unwrap_or(0);
                    self.base.byte_position += 1;
                    self.bit_position = 8;
                } else {
                    self.current_byte = 0;
                    self.bit_position = 0;
                    break;
                }
                continue;
            }
            self.bit_position -= bits_left;
            self.current_byte &= 255 >> (8 - self.bit_position);
            break;
        }
        result
    }

    /// 覆盖 `ScratchSoundPlayer.interpolatedSample` 的取样函数。
    pub fn get_sample(&mut self) -> i32 {
        self.get_squeak_sample()
    }
}

impl std::ops::Deref for SqueakSoundPlayer {
    type Target = ScratchSoundPlayer;
    fn deref(&self) -> &Self::Target {
        &self.base
    }
}
impl std::ops::DerefMut for SqueakSoundPlayer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_bits_and_decode_4bit() {
        // 4-bit 模式，indexTable 16 项；先测试位读取：0xFF 的前 4 位 = 0xF(15)
        let mut p = SqueakSoundPlayer::new(&[0xFF, 0x00], 4, 22050.0);
        assert_eq!(p.next_bits(), 15);
        assert_eq!(p.next_bits(), 15);
        assert_eq!(p.next_bits(), 0);
        assert_eq!(p.next_bits(), 0);
        // 解码：4-bit 码 0x5（正号、值 5）：step 7 -> delta = 7 + 1 = 8（AS3 中
        // step 在 3 次循环右移后归零，故最小值码 0 的 delta 为 0）
        let mut p2 = SqueakSoundPlayer::new(&[0x55, 0x55], 4, 22050.0);
        let first = p2.get_squeak_sample();
        let second = p2.get_squeak_sample();
        assert_eq!(first, 8);
        // 第二码 index 已被第一条更新 +4 -> step 11，delta = 11 + 2 + 1 = 14
        assert_eq!(second, 22);
        // 全 1 码（0xF）：符号位 8 置位 -> 负向；值 7 的 delta=11
        let mut p3 = SqueakSoundPlayer::new(&[0xFF, 0xFF], 4, 22050.0);
        let neg = p3.get_squeak_sample();
        assert_eq!(neg, -11);
        // 全 0 码：delta 为 0（step 在循环中右移归零）
        let mut p4 = SqueakSoundPlayer::new(&[0x00, 0x00], 4, 22050.0);
        assert_eq!(p4.get_squeak_sample(), 0);
        // 2/3/5-bit 索引表长度
        assert_eq!(SqueakSoundPlayer::new(&[], 2, 22050.0).index_table.len(), 2);
        assert_eq!(SqueakSoundPlayer::new(&[], 3, 22050.0).index_table.len(), 4);
        assert_eq!(SqueakSoundPlayer::new(&[], 5, 22050.0).index_table.len(), 16);
    }
}
