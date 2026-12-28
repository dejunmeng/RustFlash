//! `SoundBank.as` 的 Rust 移植：乐器/鼓组记录表与 `NotePlayer2` 构造。
//!
//! 采样字节来自原版 `soundbank/Instr_*.as`（编译进 SWF 的 WAV 资源），
//! 仓库中缺失，故本 crate 用空采样代替；映射表与音高/循环参数完全保留。

use crate::sound::sound_bank_data::{DRUMS, INSTRUMENTS, MIDI_DRUMS};
use crate::sound::NotePlayer2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteRecord {
    pub max_key: i32,
    pub sample_name: &'static str,
    pub root_key: f64,
    pub loop_start: i32,
    pub loop_end: i32,
    pub env: Option<[f64; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrumRecord {
    pub sample_name: &'static str,
    pub semitone: i32,
    pub loop_start: Option<i32>,
    pub loop_end: Option<i32>,
    pub env: Option<[f64; 3]>,
}

pub const INSTRUMENT_NAMES: [&str; 21] = [
    "Piano",
    "Electric Piano",
    "Organ",
    "Guitar",
    "Electric Guitar",
    "Bass",
    "Pizzicato",
    "Cello",
    "Trombone",
    "Clarinet",
    "Saxophone",
    "Flute",
    "Wooden Flute",
    "Bassoon",
    "Choir",
    "Vibraphone",
    "Music Box",
    "Steel Drum",
    "Marimba",
    "Synth Lead",
    "Synth Pad",
];

pub const DRUM_NAMES: [&str; 30] = [
    "Kick Drum",
    "Side Stick",
    "Snare Drum",
    "Floor Tom",
    "Low Tom",
    "Mid Tom",
    "High Tom",
    "Closed Hi-Hat",
    "Pedal Hi-Hat",
    "Open Hi-Hat",
    "Crash Cymbal",
    "Tambourine",
    "Hand Clap",
    "High Wood Block",
    "Low Wood Block",
    "Claves",
    "Cowbell",
    "Mute Triangle",
    "Open Triangle",
    "High Bongo",
    "Low Bongo",
    "Mute High Conga",
    "Open High Conga",
    "Low Conga",
    "Cabasa",
    "Maracas",
    "Short Guiro",
    "Long Guiro",
    "Vibraslap",
    "Open Cuica",
];

pub struct SoundBank;

impl SoundBank {
    pub fn instrument_names() -> &'static [&'static str] {
        &INSTRUMENT_NAMES
    }

    pub fn drum_names() -> &'static [&'static str] {
        &DRUM_NAMES
    }

    /// 对应 `pitchForKey`：MIDI 键位到频率。
    pub fn pitch_for_key(key: f64) -> f64 {
        440.0 * 2f64.powf((key - 69.0) / 12.0)
    }

    /// 对应 `getNoteRecord`：按 `maxKey` 找首个 `key <= maxKey`，否则最后一条。
    pub fn get_note_record(instrument: i32, key: i32) -> &'static NoteRecord {
        let inst = if instrument < 0 || instrument as usize >= INSTRUMENTS.len() {
            0
        } else {
            instrument as usize
        };
        let records = INSTRUMENTS[inst];
        for rec in records {
            if key <= rec.max_key {
                return rec;
            }
        }
        records.last().expect("non-empty instrument records")
    }

    /// 对应 `getNotePlayer`；采样资源缺失时传入空字节数据。
    pub fn get_note_player(instrument: i32, key: i32) -> NotePlayer2 {
        let rec = Self::get_note_record(instrument, key);
        NotePlayer2::new(
            None,
            Self::pitch_for_key(rec.root_key),
            rec.loop_start,
            rec.loop_end,
            rec.env,
        )
    }

    fn get_drum_record(drum: i32, midi: bool) -> &'static DrumRecord {
        let record = if midi {
            let idx = drum - 35;
            if idx < 0 || idx as usize >= MIDI_DRUMS.len() {
                None
            } else {
                Some(&MIDI_DRUMS[idx as usize])
            }
        } else {
            let idx = drum - 1;
            if idx < 0 || idx as usize >= DRUMS.len() {
                None
            } else {
                Some(&DRUMS[idx as usize])
            }
        };
        record.unwrap_or(&DRUMS[2])
    }

    /// 对应 `getDrumPlayer(drum, midi, velocity)`。
    ///
    /// 原版反编译出一个临时 `NotePlayer2` 调 `setNoteAndDuration` 的伪影；
    /// 这里按其真实语义把返回的播放器设为 `60 + semitone`、时值 0。
    pub fn get_drum_player(drum: i32, midi: bool, _velocity: Option<f64>) -> NotePlayer2 {
        let rec = Self::get_drum_record(drum, midi);
        let loop_start = rec.loop_start.unwrap_or(-1);
        let loop_end = rec.loop_end.unwrap_or(-1);
        let env = rec.env;
        let mut player = NotePlayer2::new(
            None,
            Self::pitch_for_key(60.0),
            loop_start,
            loop_end,
            env,
        );
        player.set_note_and_duration(60.0 + rec.semitone as f64, 0.0);
        player
    }

    /// 对应 `checkInstruments`：检查采样/循环表一致性并返回问题列表。
    /// 由于采样资源全部缺失，报告缺失的采样名与长度问题（不打印日志）。
    pub fn check_instruments() -> Vec<String> {
        let mut issues = Vec::new();
        let mut missing = std::collections::HashSet::new();
        for inst in INSTRUMENTS {
            for rec in inst.iter() {
                if missing.insert(rec.sample_name) {
                    issues.push(format!("missing sample: {}", rec.sample_name));
                }
                if rec.loop_start >= 0 {
                    let loop_len = rec.loop_end - rec.loop_start;
                    if loop_len < 1 {
                        issues.push(format!("bad loop length: {}", loop_len));
                    }
                }
            }
        }
        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_lookup_and_pitch() {
        assert_eq!(INSTRUMENTS.len(), 21);
        assert_eq!(DRUMS.len(), 30);
        assert_eq!(MIDI_DRUMS.len(), 47);
        assert_eq!(SoundBank::instrument_names()[0], "Piano");
        assert_eq!(SoundBank::drum_names()[0], "Kick Drum");
        assert!((SoundBank::pitch_for_key(69.0) - 440.0).abs() < 1e-9);
        // instrument 越界回退 0
        let r = SoundBank::get_note_record(-1, 100);
        assert_eq!(r.sample_name, "AcousticPiano_D7");
        // key 小于首条 maxKey 命中第一条
        let r = SoundBank::get_note_record(0, 30);
        assert_eq!(r.sample_name, "AcousticPiano_As3");
        // key 超过最大 maxKey 回退最后一条
        let r = SoundBank::get_note_record(0, 200);
        assert_eq!(r.max_key, 128);
        // 鼓组：1-based 普通鼓；越界回退 SnareDrum（drums[2]）
        let d = SoundBank::get_drum_record(1, false);
        assert_eq!(d.sample_name, "BassDrum");
        assert_eq!(d.semitone, -7);
        let d = SoundBank::get_drum_record(999, false);
        assert_eq!(d.sample_name, "SnareDrum");
        // midi 鼓 35-based
        let d = SoundBank::get_drum_record(35, true);
        assert_eq!(d.sample_name, "BassDrum");
        // 返回播放器已按 60+semitone 设置音高
        let p = SoundBank::get_drum_player(1, false, None);
        // 非循环空采样：setNoteAndDuration(note,0) 后 step= freq(53)/(2*pitch(60))
        // 注意 pitchForKey(60) 是 C4=261.6256 而非 A4=440
        let expected =
            SoundBank::pitch_for_key(53.0) / (2.0 * SoundBank::pitch_for_key(60.0));
        assert!((p.base.step_size - expected).abs() < 1e-9);
        assert_eq!(p.samples_remaining, 0);
    }

    #[test]
    fn note_player_loop_env_from_record() {
        // key=60 命中 maxKey=62 的 AcousticPiano_C6 记录（env [0,80,16]）
        let p = SoundBank::get_note_player(0, 60);
        assert!(p.is_looped);
        assert_eq!(p.loop_point, 13042);
        assert_eq!(p.base.end_offset, 13276);
        // env[0]=0 -> attackEnd=0; holdEnd=0+int(80*44.1)=3528
        assert_eq!(p.attack_end, 0);
        assert_eq!(p.hold_end, 3528);
        // SteelDrum_D5 loopStart=-1 不循环
        let p2 = SoundBank::get_note_player(17, 100);
        assert!(!p2.is_looped);
    }
}
