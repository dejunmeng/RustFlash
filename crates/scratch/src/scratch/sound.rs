//! `ScratchSound.as` + `WAVFile` 基础解析的 Rust 移植。

use crate::json::Json;
use crate::utils::md5;

/// `ScratchSound.editorData`：声音编辑器的样本、缩略波形与撤销栈。
#[derive(Clone, Debug, Default)]
pub struct SoundEditorData {
    pub samples: Vec<i16>,
    pub condensed_samples: Vec<i32>,
    pub samples_per_condensed_sample: i32,
    pub undo_list: Vec<SoundUndoRecord>,
    pub undo_index: usize,
}

/// 撤销栈记录：`[samples, condensedSamples, samplesPerCondensedSample]`。
#[derive(Clone, Debug, PartialEq)]
pub struct SoundUndoRecord {
    pub samples: Vec<i16>,
    pub condensed_samples: Vec<i32>,
    pub samples_per_condensed_sample: i32,
}

#[derive(Clone, Debug, Default)]
pub struct ScratchSound {
    pub sound_name: String,
    pub sound_id: i32,
    pub md5: Option<String>,
    pub sound_data: Option<Vec<u8>>,
    pub format: String,
    pub rate: i32,
    pub sample_count: i32,
    pub channels: i32,
    pub bits_per_sample: i32,
    pub editor_data: Option<SoundEditorData>,
}

impl ScratchSound {
    pub fn new(name: &str, wav_data: Option<Vec<u8>>) -> Self {
        let mut s = Self {
            sound_name: name.to_string(),
            sound_id: 0,
            md5: None,
            sound_data: wav_data.clone(),
            format: String::new(),
            rate: 44100,
            sample_count: 0,
            channels: 1,
            bits_per_sample: 16,
            editor_data: None,
        };
        if let Some(data) = wav_data {
            match parse_wav_info(&data) {
                Some(info) => {
                    s.rate = info.samples_per_second;
                    s.sample_count = info.sample_count;
                    s.channels = 1;
                    if info.encoding == 17 {
                        s.format = "adpcm".to_string();
                    } else if info.encoding == 85 {
                        s.init_mp3(&data);
                    }
                }
                None => {
                    s.init_mp3(&data);
                }
            }
        }
        s
    }

    pub fn init_mp3(&mut self, data: &[u8]) {
        self.format = "mp3".to_string();
        self.sound_data = Some(data.to_vec());
        if let Some(info) = crate::scratch::sound::parse_mp3_info(data) {
            if info.sampling_rate != 0 && info.sample_count != 0 && info.channels != 0 {
                self.rate = info.sampling_rate;
                self.sample_count = info.sample_count;
                self.channels = info.channels;
                return;
            }
        }
        // 原版在信息无效时把数据替换成空 WAV
        self.format.clear();
        self.sample_count = 0;
        self.sound_data = Some(encode_empty_wav());
    }

    pub fn get_length_in_msec(&self) -> f64 {
        if self.rate == 0 {
            return 0.0;
        }
        1000.0 * self.sample_count as f64 / self.rate as f64
    }

    /// `ScratchSound.duplicate`: 先取出 PCM 样本，再以未压缩 16-bit WAV 重建副本。
    pub fn duplicate(&self) -> Self {
        let mut source = self.clone();
        let samples = source.get_samples();
        let mut out = Self::new(&self.sound_name, None);
        out.save_edits(&samples, self.rate);
        out
    }

    /// `ScratchSound.saveEdits`: 用 PCM16 样本重建未压缩 WAV 并清空 md5。
    pub fn save_edits(&mut self, samples: &[i16], rate: i32) {
        let mut pcm = Vec::with_capacity(samples.len() * 2);
        for s in samples {
            pcm.extend_from_slice(&s.to_le_bytes());
        }
        self.md5 = None;
        self.sound_data = Some(encode_wav_pcm16_bytes(&pcm, rate));
        self.format.clear();
        self.rate = rate;
        self.sample_count = samples.len() as i32;
        self.channels = 1;
        self.bits_per_sample = 16;
    }

    /// `ScratchSound.getSamples`: 返回 PCM16 样本；squeak 格式会先转换并写回。
    pub fn get_samples(&mut self) -> Vec<i16> {
        if self.format == "mp3" {
            return Vec::new();
        }
        if self.format == "squeak" {
            self.prepare_to_save();
        }
        self.sound_data
            .as_deref()
            .map(extract_samples)
            .unwrap_or_default()
    }

    pub fn write_json(&self) -> Json {
        let mut o = Json::object();
        o.set("soundName", Json::String(self.sound_name.clone()));
        o.set("soundID", Json::Number(self.sound_id as f64));
        o.set(
            "md5",
            self.md5.clone().map(Json::String).unwrap_or(Json::Null),
        );
        o.set("sampleCount", Json::Number(self.sample_count as f64));
        o.set("rate", Json::Number(self.rate as f64));
        o.set("format", Json::String(self.format.clone()));
        o
    }

    pub fn read_json(&mut self, j: &Json) {
        self.sound_name = j.get_str("soundName").unwrap_or_default();
        self.sound_id = j.get_f64("soundID").map(|v| v as i32).unwrap_or(0);
        self.md5 = j.get_str("md5");
        self.sample_count = j.get_f64("sampleCount").map(|v| v as i32).unwrap_or(0);
        self.rate = j.get_f64("rate").map(|v| v as i32).unwrap_or(44100);
        self.format = j.get_str("format").unwrap_or_default();
    }

    pub fn prepare_to_save(&mut self) {
        if self.format == "squeak" {
            let raw = self.sound_data.clone().unwrap_or_default();
            let pcm = SqueakSoundDecoder::new(self.bits_per_sample).decode(&raw);
            self.sample_count = (pcm.len() / 2) as i32;
            let wav = encode_wav_adpcm(&pcm, self.sample_count, self.rate);
            self.sound_data = Some(wav);
            self.format = "adpcm".to_string();
            self.bits_per_sample = 4;
        }
        if self.md5.is_none() {
            if let Some(data) = &self.sound_data {
                let ext = if self.format == "mp3" { ".mp3" } else { ".wav" };
                self.md5 = Some(format!("{}{}", md5::hash_binary(data), ext));
            }
        }
    }

    pub fn is_wav(data: &[u8]) -> bool {
        data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WAVE"
    }
}

#[derive(Clone, Debug)]
pub struct WavInfo {
    pub samples_per_second: i32,
    pub sample_count: i32,
    pub encoding: i32,
    pub channels: i32,
    pub bits_per_sample: i32,
    pub adpcm_block_size: i32,
    pub sample_data_start: usize,
    pub sample_data_size: usize,
}

/// 对应 `WAVFile.decode`：解析 WAV 头与关键块。
pub fn parse_wav_info(data: &[u8]) -> Option<WavInfo> {
    if !ScratchSound::is_wav(data) {
        return None;
    }
    let fmt = extract_wav_chunk(data, b"fmt ")?;
    if fmt.len() < 16 {
        return None;
    }
    let encoding = i16::from_le_bytes([fmt[0], fmt[1]]) as i32;
    let channels = i16::from_le_bytes([fmt[2], fmt[3]]) as i32;
    let rate = i32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]);
    let block_align = i16::from_le_bytes([fmt[12], fmt[13]]) as i32;
    let bits = i16::from_le_bytes([fmt[14], fmt[15]]) as i32;
    let _ = block_align;
    let (sample_data_start, sample_data_size) = data_chunk_start_and_size(data).unwrap_or((0, 0));
    let mut sample_count = 0i32;
    let mut adpcm_block_size = 0i32;
    match encoding {
        1 => {
            if bits != 8 && bits != 16 {
                return None;
            }
            sample_count = if bits == 8 {
                sample_data_size as i32
            } else {
                (sample_data_size / 2) as i32
            };
        }
        17 => {
            if fmt.len() < 20 {
                return None;
            }
            if channels != 1 {
                return None;
            }
            let samples_per_block = i16::from_le_bytes([fmt[18], fmt[19]]) as i32;
            adpcm_block_size = (samples_per_block - 1) / 2 + 4;
            let fact = extract_wav_chunk(data, b"fact").unwrap_or_default();
            if fact.len() == 4 {
                sample_count = i32::from_le_bytes([fact[0], fact[1], fact[2], fact[3]]);
            } else {
                sample_count = (2 * sample_data_size) as i32;
            }
        }
        85 => {
            let fact = extract_wav_chunk(data, b"fact").unwrap_or_default();
            if fact.len() == 4 {
                sample_count = i32::from_le_bytes([fact[0], fact[1], fact[2], fact[3]]);
            }
        }
        _ => return None,
    }
    Some(WavInfo {
        samples_per_second: rate,
        sample_count,
        encoding,
        channels,
        bits_per_sample: bits,
        adpcm_block_size,
        sample_data_start,
        sample_data_size,
    })
}

/// `WAVFile.extractChunk`: 找不到块时返回空数组，块长度超出剩余字节时返回 `None`。
fn extract_wav_chunk(data: &[u8], target: &[u8; 4]) -> Option<Vec<u8>> {
    let mut pos = 12usize;
    while data.len().saturating_sub(pos) > 8 {
        if pos + 8 > data.len() {
            break;
        }
        let id = &data[pos..pos + 4];
        let size = u32::from_le_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]])
            as usize;
        pos += 8;
        if id == target {
            if size > data.len() - pos {
                return None;
            }
            return Some(data[pos..pos + size].to_vec());
        }
        pos = pos.checked_add(size)?;
    }
    Some(Vec::new())
}

/// `WAVFile.dataChunkStartAndSize`: 返回 `(data 起始偏移, 长度)`，无合法块返回 `None`。
fn data_chunk_start_and_size(data: &[u8]) -> Option<(usize, usize)> {
    let mut pos = 12usize;
    while data.len().saturating_sub(pos) >= 8 {
        if pos + 8 > data.len() {
            break;
        }
        let id = &data[pos..pos + 4];
        let size = u32::from_le_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]])
            as usize;
        pos += 8;
        if id == b"data" {
            if size > data.len() - pos {
                return None;
            }
            return Some((pos, size));
        }
        pos = pos.checked_add(size)?;
    }
    None
}

/// `WAVFile.extractSamples`: 把 WAV（PCM 8/16-bit 或 IMA ADPCM）解码为 16-bit 样本。
pub fn extract_samples(data: &[u8]) -> Vec<i16> {
    let Some(info) = parse_wav_info(data) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if info.encoding == 1 {
        let mut pos = info.sample_data_start;
        let mut count = info.sample_count.max(0);
        while count > 0 {
            count -= 1;
            let sample = if info.bits_per_sample == 8 {
                let b = data.get(pos).copied().unwrap_or(0) as i32;
                pos += 1;
                (b - 128) << 8
            } else {
                let lo = data.get(pos).copied().unwrap_or(0);
                let hi = data.get(pos + 1).copied().unwrap_or(0);
                pos += 2;
                i16::from_le_bytes([lo, hi]) as i32
            };
            out.push(sample as i16);
        }
    } else if info.encoding == 17 {
        let start = info.sample_data_start;
        let size = info.sample_data_size;
        let chunk = if start <= data.len() && size <= data.len() - start {
            &data[start..start + size]
        } else {
            &[][..]
        };
        let decoded = ima_decompress(chunk, info.adpcm_block_size);
        let mut i = 0usize;
        while i + 1 < decoded.len() {
            out.push(i16::from_le_bytes([decoded[i], decoded[i + 1]]));
            i += 2;
        }
    }
    out
}

/// IMA ADPCM 步长表（`WAVFile.stepTable` / `SqueakSoundDecoder.stepSizeTable`）。
pub const STEP_TABLE: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// `WAVFile.indexTable`（4-bit IMA ADPCM 码字对应的索引修正）。
const IMA_INDEX_TABLE: [i32; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];

/// `SqueakSoundDecoder`：把 Squeak 变长位流 IMA-ADPCM 解为小端 PCM16 字节。
pub struct SqueakSoundDecoder {
    bits_per_sample: i32,
    current_byte: i32,
    bit_position: i32,
    index_table: Vec<i32>,
    sign_mask: i32,
    value_high_bit: i32,
}

impl SqueakSoundDecoder {
    pub fn new(bits_per_sample: i32) -> Self {
        let index_table: Vec<i32> = match bits_per_sample {
            2 => vec![-1, 2, -1, 2],
            3 => vec![-1, -1, 2, 4, -1, -1, 2, 4],
            4 => vec![
                -1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8,
            ],
            5 => vec![
                -1, -1, -1, -1, -1, -1, -1, -1, 1, 2, 4, 6, 8, 10, 13, 16, -1, -1, -1, -1, -1,
                -1, -1, -1, 1, 2, 4, 6, 8, 10, 13, 16,
            ],
            _ => Vec::new(),
        };
        let sign_mask = if (1..=31).contains(&bits_per_sample) {
            1 << (bits_per_sample - 1)
        } else {
            0
        };
        let value_high_bit = sign_mask >> 1;
        Self {
            bits_per_sample,
            current_byte: 0,
            bit_position: 0,
            index_table,
            sign_mask,
            value_high_bit,
        }
    }

    pub fn decode(&mut self, data: &[u8]) -> Vec<u8> {
        if self.index_table.is_empty() || self.bits_per_sample <= 1 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut predictor = 0i32;
        let mut index = 0usize;
        let mut pos = 0usize;
        loop {
            let code = self.next_code(data, &mut pos);
            if code < 0 {
                break;
            }
            let mut step = STEP_TABLE[index];
            let mut diff = 0i32;
            let mut high = self.value_high_bit;
            while high > 0 {
                if code & high != 0 {
                    diff += step;
                }
                step >>= 1;
                high >>= 1;
            }
            diff += step;
            predictor += if code & self.sign_mask != 0 {
                -diff
            } else {
                diff
            };
            let idx_adjust = *self.index_table.get(code as usize).unwrap_or(&0);
            index = (index as i32 + idx_adjust).clamp(0, 88) as usize;
            predictor = predictor.clamp(-32768, 32767);
            out.extend_from_slice(&(predictor as i16).to_le_bytes());
        }
        out
    }

    /// 复刻 `SqueakSoundDecoder.nextCode` 的位提取（含末尾不完整码字丢弃的怪癖）。
    fn next_code(&mut self, data: &[u8], pos: &mut usize) -> i32 {
        let mut total = 0i32;
        let mut bits = self.bits_per_sample;
        loop {
            let diff = bits - self.bit_position;
            if diff < 0 {
                total += self.current_byte >> (-diff);
            } else {
                total += self.current_byte << diff;
            }
            if diff > 0 {
                bits -= self.bit_position;
                if *pos < data.len() {
                    self.current_byte = data[*pos] as i32;
                    *pos += 1;
                    self.bit_position = 8;
                } else {
                    self.current_byte = 0;
                    self.bit_position = 0;
                    return -1;
                }
                continue;
            }
            self.bit_position -= bits;
            let mask = 255i32 >> (8 - self.bit_position);
            self.current_byte &= mask;
            break;
        }
        total
    }
}

/// `WAVFile.encode(..., true)`: 把 PCM16 字节压缩为 IMA ADPCM WAV（512 字节块）。
pub fn encode_wav_adpcm(pcm_le: &[u8], sample_count: i32, rate: i32) -> Vec<u8> {
    let compressed = ima_compress(pcm_le, 512);
    write_compressed_wav(rate, &compressed, sample_count, 512)
}

fn write_compressed_wav(rate: i32, compressed: &[u8], sample_count: i32, block_size: i32) -> Vec<u8> {
    let samples_per_block = 2 * (block_size - 4) + 1;
    let byte_rate = ((2.0 * block_size as f64 / samples_per_block as f64) * (rate as f64 / 2.0))
        .floor() as i32;
    let mut out = Vec::with_capacity(60 + compressed.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((compressed.len() as i32 + 52) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&20u32.to_le_bytes());
    out.extend_from_slice(&17u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(rate as u32).to_le_bytes());
    out.extend_from_slice(&(byte_rate as u32).to_le_bytes());
    out.extend_from_slice(&(block_size as i16).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&(samples_per_block as i16).to_le_bytes());
    out.extend_from_slice(b"fact");
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(&(sample_count as u32).to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
    out.extend_from_slice(compressed);
    out
}

/// `WAVFile.imaCompress`: 按 512 字节块编码 IMA ADPCM（块头 4 字节 + 508 字节码字）。
fn ima_compress(pcm_le: &[u8], block_size: i32) -> Vec<u8> {
    let block_size = block_size.max(5) as usize;
    let samples_per_block = 2 * (block_size - 4) + 1;
    let blocks = (((pcm_le.len() as f64 / 2.0) + samples_per_block as f64 - 1.0)
        / samples_per_block as f64)
        .floor() as usize;
    let total_slots = samples_per_block * blocks;
    let mut out = Vec::new();
    let mut predictor = 0i32;
    let mut index = 0i32;
    let mut pending_nibble = -1i32;
    let mut pos = 0usize;
    let limit = pcm_le.len() as i64 - 2;
    for _ in 0..total_slots {
        let sample = if (pos as i64) <= limit {
            let v = i16::from_le_bytes([pcm_le[pos], pcm_le[pos + 1]]) as i32;
            pos += 2;
            v
        } else {
            0
        };
        if out.len() % block_size == 0 {
            out.extend_from_slice(&(sample as i16).to_le_bytes());
            out.push(index as u8);
            out.push(0);
            predictor = sample;
            continue;
        }
        let mut diff = sample - predictor;
        let step0 = STEP_TABLE[index.clamp(0, 88) as usize];
        let mut step = step0;
        let mut code = 0i32;
        let mut delta = 0i32;
        if diff < 0 {
            code = 8;
            diff = -diff;
        }
        if diff >= step {
            code |= 4;
            diff -= step;
            delta += step;
        }
        step >>= 1;
        if diff >= step {
            code |= 2;
            diff -= step;
            delta += step;
        }
        step >>= 1;
        if diff >= step {
            code |= 1;
            delta += step;
        }
        delta += step >> 1;
        if pending_nibble < 0 {
            pending_nibble = code;
        } else {
            out.push(((code << 4) | pending_nibble) as u8);
            pending_nibble = -1;
        }
        predictor += if code & 8 != 0 { -delta } else { delta };
        predictor = predictor.clamp(-32768, 32767);
        index = (index + IMA_INDEX_TABLE[code as usize]).clamp(0, 88);
    }
    if pending_nibble >= 0 {
        out.push(pending_nibble as u8);
    }
    out
}

/// `WAVFile.imaDecompress`: 块头读取初始 predictor/index，码字低半字节在前。
fn ima_decompress(data: &[u8], block_size: i32) -> Vec<u8> {
    let block_size = block_size.max(1) as usize;
    let mut out = Vec::new();
    let mut pos = 0usize;
    let mut predictor = 0i32;
    let mut index = 0usize;
    let mut pending = -1i32;
    loop {
        if pos % block_size == 0 && pending < 0 {
            if pos >= data.len() {
                break;
            }
            let lo = data.get(pos).copied().unwrap_or(0);
            let hi = data.get(pos + 1).copied().unwrap_or(0);
            let idx = data.get(pos + 2).copied().unwrap_or(0) as usize;
            pos += 4;
            predictor = i16::from_le_bytes([lo, hi]) as i32;
            index = idx.min(88);
            out.extend_from_slice(&(predictor as i16).to_le_bytes());
            continue;
        }
        let code;
        if pending < 0 {
            if pos >= data.len() {
                break;
            }
            pending = data[pos] as i32;
            pos += 1;
            code = pending & 15;
        } else {
            code = (pending >> 4) & 15;
            pending = -1;
        }
        let step = STEP_TABLE[index];
        let mut delta = 0i32;
        if code & 4 != 0 {
            delta += step;
        }
        if code & 2 != 0 {
            delta += step >> 1;
        }
        if code & 1 != 0 {
            delta += step >> 2;
        }
        delta += step >> 3;
        index = (index as i32 + IMA_INDEX_TABLE[code as usize]).clamp(0, 88) as usize;
        predictor += if code & 8 != 0 { -delta } else { delta };
        predictor = predictor.clamp(-32768, 32767);
        out.extend_from_slice(&(predictor as i16).to_le_bytes());
    }
    out
}

pub fn encode_empty_wav() -> Vec<u8> {
    encode_wav_pcm16(&[], 44100)
}

/// 直接以已有 PCM16 小端字节写出标准 WAV（对应 `WAVFile.writeUncompressed`）。
/// 与 [`encode_wav_pcm16`] 的区别是保留传入字节原样（长度可为奇数，头部按原版
/// `2 * (len / 2)` 语义写入）。
pub fn encode_wav_pcm16_bytes(pcm_le: &[u8], rate: i32) -> Vec<u8> {
    let len = pcm_le.len();
    let mut out = Vec::with_capacity(44 + len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + len) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(rate as u32).to_le_bytes());
    out.extend_from_slice(&((rate as u32).saturating_mul(2)).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(len as u32).to_le_bytes());
    out.extend_from_slice(pcm_le);
    out
}

pub fn encode_wav_pcm16(samples: &[i16], rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Mp3Info {
    pub sampling_rate: i32,
    pub sample_count: i32,
    pub channels: i32,
}

/// 简化的 MP3 帧头扫描（对应 `MP3FileReader.getInfo` 的主要用途：
/// 从文件估计采样率/声道/时长；精确样本数在原版也依赖扫描或估算）。
pub fn parse_mp3_info(data: &[u8]) -> Option<Mp3Info> {
    // 跳过 ID3v2 标签
    let mut pos = 0usize;
    if data.len() >= 10 && &data[0..3] == b"ID3" {
        let size = ((data[6] as usize & 0x7F) << 21)
            | ((data[7] as usize & 0x7F) << 14)
            | ((data[8] as usize & 0x7F) << 7)
            | (data[9] as usize & 0x7F);
        pos = 10 + size;
    }
    let bitrates = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
    ];
    let rates = [44100, 48000, 32000];
    let mut rate = 0;
    let mut channels = 0;
    let mut sample_count = 0;
    let mut first = true;
    while pos + 4 <= data.len() {
        let h = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
        if (h >> 21) & 0x7FF == 0x7FF {
            let version = (h >> 19) & 3; // 3=MPEG1,2=MPEG2,0=MPEG2.5
            let layer = (h >> 17) & 3;
            let bitrate_idx = ((h >> 12) & 0xF) as usize;
            let rate_idx = ((h >> 10) & 3) as usize;
            if layer == 1 && bitrate_idx > 0 && bitrate_idx < 15 && rate_idx < 3 {
                let sr = match version {
                    3 => rates[rate_idx],
                    2 => rates[rate_idx] / 2,
                    0 => rates[rate_idx] / 4,
                    _ => 0,
                };
                let bitrate = bitrates[bitrate_idx] as i32 * 1000;
                let ch = if (h >> 6) & 3 == 3 { 1 } else { 2 };
                // 帧大小（Layer III）：144 * bitrate / rate * (MPEG1?1:1) 等
                let pad = ((h >> 9) & 1) as i32;
                let samples_per_frame = if version == 3 { 1152 } else { 576 };
                let frame_size = (if version == 3 { 144 } else { 72 } * bitrate / sr) as usize
                    + pad as usize;
                if first {
                    rate = sr;
                    channels = ch;
                    first = false;
                }
                if frame_size >= 4 && pos + frame_size <= data.len() {
                    sample_count += samples_per_frame;
                    pos += frame_size;
                    continue;
                }
            }
        }
        pos += 1;
    }
    if rate == 0 {
        return None;
    }
    Some(Mp3Info {
        sampling_rate: rate,
        sample_count,
        channels,
    })
}

/// 播放事件记录（对应原版 `ScratchSoundPlayer` / `SoundBank` 的可观察效果）。
#[derive(Clone, Debug)]
pub struct SoundEvent {
    pub kind: String,
    pub sound_name: String,
    pub target: String,
    pub start_ms: f64,
    pub duration_ms: f64,
    pub volume: f64,
    pub instrument: i32,
    pub note: f64,
    pub drum: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squeak_decoder_bits4_basic_codes() {
        let mut dec = SqueakSoundDecoder::new(4);
        let pcm = dec.decode(&[0xF0]);
        let samples: Vec<i16> = pcm
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        // 0xF: 负向最大码（step=7 -> 11），0x0: 正向最小码（stepTable[8]=16 -> +4）
        assert_eq!(samples, vec![-11, -9]);
    }

    #[test]
    fn wav_adpcm_roundtrip_header_and_first_block() {
        let samples = [1000i16, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let mut pcm = Vec::new();
        for s in samples {
            pcm.extend_from_slice(&s.to_le_bytes());
        }
        let wav = encode_wav_adpcm(&pcm, samples.len() as i32, 22050);
        assert_eq!(&wav[0..4], b"RIFF");
        let info = parse_wav_info(&wav).expect("adpcm wav info");
        assert_eq!(info.encoding, 17);
        assert_eq!(info.samples_per_second, 22050);
        assert_eq!(info.sample_count, samples.len() as i32);
        assert_eq!(info.adpcm_block_size, 512);
        assert_eq!(info.sample_data_size, 512);
        assert_eq!(wav.len(), 60 + 512);
        let decoded = extract_samples(&wav);
        assert_eq!(decoded.len(), 1017);
        assert_eq!(decoded[0], 1000);
        // 从 1000 跳到 0：首个码字为最大负步长，预测值 1000 - 11 = 989
        assert_eq!(decoded[1], 989);
    }

    #[test]
    fn parse_wav_info_uncompressed_pcm() {
        let wav = encode_wav_pcm16(&[1, -2, 3], 11025);
        let info = parse_wav_info(&wav).unwrap();
        assert_eq!(info.encoding, 1);
        assert_eq!(info.samples_per_second, 11025);
        assert_eq!(info.sample_count, 3);
        assert_eq!(extract_samples(&wav), vec![1, -2, 3]);
    }
}
