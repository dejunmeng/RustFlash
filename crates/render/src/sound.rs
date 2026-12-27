//! Sound decoding: port of the C++ player's `CAdpcmDecomp` / `CPCMDecomp`
//! MP3 samples are passed through raw to
//! the browser's Web Audio decoder; uncompressed PCM and ADPCM are decoded to
//! interleaved 16-bit little-endian PCM.

use crate::swf::{SoundDef, SoundInfo};

#[derive(Clone, Debug)]
pub enum SoundEvent {
    Play { id: u16, info: SoundInfo },
    StopAll,
}

/// Decoded sound ready for the browser.
#[derive(Clone, Debug)]
pub struct DecodedSound {
    /// 0 = PCM16 little-endian interleaved, 1 = MP3 frame data.
    pub kind: i32,
    pub rate: u32,
    pub channels: u8,
    /// MP3 encoder delay in samples to skip after decoding.
    pub delay: u32,
    pub data: Vec<u8>,
}

/// Accumulated state for a Flash "stream" sync sound (SoundStreamHead tag 18
/// plus the SoundStreamBlock tag 19 tags spread over the timeline). The wasm
/// side collects the MP3 payloads as frames play; the web side feeds them to a
/// MediaSource('audio/mpeg') element and resyncs to the timeline. `epoch`
/// changes whenever accumulation restarts (new head tag, movie loop,
/// restart/seek) so consumers can rebuild their decoder state from scratch.
#[derive(Clone, Debug)]
pub struct StreamState {
    /// Stream format byte from the head tag (e.g. 0x26 = MP3 11 kHz).
    pub format: u8,
    /// Samples per timeline frame from the head tag (SampleCount, 552 for a1.swf).
    pub sample_count: u16,
    /// Latency seek from the head tag (present for MP3 streams only).
    pub delay: u16,
    /// True once a SoundStreamHead has been seen.
    pub head_seen: bool,
    /// Accumulated MP3 payload bytes (per-block 4-byte headers stripped),
    /// i.e. a plain continuously-playable MP3 stream.
    pub buf: Vec<u8>,
    /// `cur_frame` when the first payload byte arrived (-1 = none yet).
    pub start_frame: i32,
    /// Frame of the most recently seen block (-1 = none); detects movie loops.
    pub last_frame: i32,
    /// Sum of the per-block sample counts declared in block headers.
    pub samples: u64,
    /// Number of non-empty blocks appended.
    pub blocks: u32,
    /// Bumped on every accumulation reset.
    pub epoch: u32,
}

impl Default for StreamState {
    fn default() -> Self {
        Self {
            format: 0,
            sample_count: 0,
            delay: 0,
            head_seen: false,
            buf: Vec::new(),
            start_frame: -1,
            last_frame: -1,
            samples: 0,
            blocks: 0,
            epoch: 0,
        }
    }
}

impl StreamState {
    /// Clear accumulated data but keep the head info; consumers rebuild their
    /// decoder state when `epoch` changes.
    pub fn clear_data(&mut self) {
        self.buf.clear();
        self.start_frame = -1;
        self.last_frame = -1;
        self.samples = 0;
        self.blocks = 0;
        self.epoch = self.epoch.wrapping_add(1);
    }

    pub fn is_mp3(&self) -> bool {
        self.format & 0xF0 == 0x20
    }

    /// Nominal playback rate in Hz for the head tag's rate bits
    /// (same table Ruffle uses: 5512 / 11025 / 22050 / 44100).
    pub fn rate_hz(&self) -> u32 {
        match (self.format >> 2) & 0x03 {
            0 => 5512,
            1 => 11025,
            2 => 22050,
            _ => 44100,
        }
    }

    /// True when an MP3 stream is being collected.
    pub fn active(&self) -> bool {
        self.head_seen && self.is_mp3()
    }
}

const STEPSIZE_TABLE: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

const INDEX_TABLE2: [i32; 2] = [-1, 2];
const INDEX_TABLE3: [i32; 4] = [-1, -1, 2, 4];
const INDEX_TABLE4: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];
const INDEX_TABLE5: [i32; 16] = [-1, -1, -1, -1, -1, -1, -1, -1, 1, 2, 4, 6, 8, 10, 13, 16];

pub fn decode_sound(def: &SoundDef) -> Option<DecodedSound> {
    let comp = def.compression();
    match comp {
        0x00 | 0x30 => decode_pcm(def),
        0x10 => decode_adpcm(def),
        0x20 => Some(DecodedSound {
            kind: 1,
            rate: def.rate(),
            channels: if def.stereo() { 2 } else { 1 },
            delay: def.delay as u32,
            data: def.data.clone(),
        }),
        _ => None,
    }
}

fn decode_pcm(def: &SoundDef) -> Option<DecodedSound> {
    let channels = if def.stereo() { 2usize } else { 1usize };
    let bits16 = def.sample_size() == 16;
    let bps = if bits16 { 2usize } else { 1usize };
    let bpf = bps * channels;
    if bpf == 0 {
        return None;
    }
    let avail_frames = def.data.len() / bpf;
    let requested = def.n_samples as usize;
    let frames = if requested == 0 { avail_frames } else { requested.min(avail_frames) };
    let mut out: Vec<u8> = Vec::with_capacity(frames * channels * 2);
    let src = &def.data;
    for f in 0..frames {
        for c in 0..channels {
            let off = f * bpf + c * bps;
            let v: i16 = if bits16 {
                i16::from_le_bytes([src[off], src[off + 1]])
            } else {
                (((src[off] as i32) - 128) << 8) as i16
            };
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    Some(DecodedSound {
        kind: 0,
        rate: def.rate(),
        channels: channels as u8,
        delay: 0,
        data: out,
    })
}

struct BitReader<'a> {
    data: &'a [u8],
    idx: usize,
    bitbuf: u32,
    bitpos: i32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, idx: 0, bitbuf: 0, bitpos: 0 }
    }
    fn fill(&mut self) {
        while self.bitpos <= 24 {
            let byte = if self.idx < self.data.len() {
                let b = self.data[self.idx];
                self.idx += 1;
                b
            } else {
                0
            };
            self.bitbuf = (self.bitbuf << 8) | byte as u32;
            self.bitpos += 8;
        }
    }
    fn get_bits(&mut self, n: i32) -> i32 {
        if self.bitpos < n {
            self.fill();
        }
        let shift = (32 - self.bitpos).max(0) as u32;
        let v = self.bitbuf.wrapping_shl(shift) >> (32 - n) as u32;
        self.bitpos -= n;
        v as i32
    }
    fn get_sbits(&mut self, n: i32) -> i32 {
        if self.bitpos < n {
            self.fill();
        }
        let shift = (32 - self.bitpos).max(0) as u32;
        let v = (self.bitbuf.wrapping_shl(shift) as i32) >> (32 - n);
        self.bitpos -= n;
        v
    }
}

fn decode_adpcm(def: &SoundDef) -> Option<DecodedSound> {
    let stereo = def.stereo();
    let channels = if stereo { 2usize } else { 1usize };
    let mut br = BitReader::new(&def.data);
    let nbits = br.get_bits(2) + 2;
    let index_table: &[i32] = match nbits {
        2 => &INDEX_TABLE2,
        3 => &INDEX_TABLE3,
        4 => &INDEX_TABLE4,
        5 => &INDEX_TABLE5,
        _ => return None,
    };
    let k0 = 1 << (nbits - 2);
    let signmask = 1 << (nbits - 1);
    // Clamp declared frame count to something plausible for the compressed
    // data size to keep malformed files from allocating unbounded memory.
    let max_frames = def.data.len().saturating_mul(8).saturating_add(4096).min(20_000_000);
    let frames = (def.n_samples as usize).min(max_frames);
    let mut out: Vec<u8> = Vec::with_capacity(frames * channels * 2);
    let mut valpred: [i32; 2] = [0, 0];
    let mut index: [i32; 2] = [0, 0];
    let mut ns: u32 = 0;
    for _ in 0..frames {
        ns = ns.wrapping_add(1);
        if (ns & 0xFFF) == 1 {
            for i in 0..channels {
                let p = br.get_sbits(16);
                valpred[i] = p;
                index[i] = br.get_bits(6).clamp(0, 88);
                out.extend_from_slice(&(p as i16).to_le_bytes());
            }
        } else {
            for i in 0..channels {
                let idx = index[i].clamp(0, 88) as usize;
                let delta = br.get_bits(nbits);
                let mut step = STEPSIZE_TABLE[idx];
                let mut vpdiff = 0i32;
                let mut k = k0;
                loop {
                    if delta & k != 0 {
                        vpdiff += step;
                    }
                    step >>= 1;
                    k >>= 1;
                    if k == 0 {
                        break;
                    }
                }
                vpdiff += step;
                if delta & signmask != 0 {
                    valpred[i] -= vpdiff;
                } else {
                    valpred[i] += vpdiff;
                }
                let mut ind = index[i] + index_table[(delta & !signmask) as usize];
                if ind < 0 {
                    ind = 0;
                } else if ind > 88 {
                    ind = 88;
                }
                index[i] = ind;
                let mut vp = valpred[i];
                if vp < -32768 {
                    vp = -32768;
                } else if vp > 32767 {
                    vp = 32767;
                }
                valpred[i] = vp;
                out.extend_from_slice(&(vp as i16).to_le_bytes());
            }
        }
    }
    Some(DecodedSound {
        kind: 0,
        rate: def.rate(),
        channels: channels as u8,
        delay: 0,
        data: out,
    })
}
