//! `primitives/SoundPrims.as` 的 Rust 移植。
//!
//! 原版通过 `ScratchSoundPlayer` / `SoundBank` 播放真实音频；本 crate 负责
//! 运行时的可观察副作用：记录 [`crate::scratch::sound::SoundEvent`] 供宿主
//! 音频层播放，并按节拍/时长阻塞线程（`startTimer`/`checkTimer`）。

use crate::blocks::BlockRef;
use crate::interpreter::Interpreter;
use crate::scratch::sound::SoundEvent;
use crate::value::Value;

/// `SoundPrims.instrumentMap`（1..128 MIDI 乐器到 Scratch 21 种音色索引）。
pub const INSTRUMENT_MAP: [i32; 128] = [
    1, 1, 1, 1, 2, 2, 4, 4, 17, 17, 17, 16, 19, 16, 17, 17, 3, 3, 3, 3, 3, 3, 3, 3, 4, 4,
    5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 8, 8, 8, 8, 8, 7, 8, 19, 8, 8, 8, 8, 15, 15,
    15, 19, 9, 9, 9, 9, 9, 9, 9, 9, 11, 11, 11, 11, 14, 14, 14, 10, 12, 12, 13, 13, 13, 13,
    12, 12, 20, 20, 20, 20, 20, 20, 20, 20, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 4, 4, 4, 4, 17, 14, 8, 10, 17, 17, 18, 19, 1, 1, 1, 1, 21, 21, 21, 21,
    21, 21, 21, 21,
];

/// Scratch 2.0 `SoundBank.instrumentNames`。
pub const INSTRUMENT_NAMES: &[&str] = &[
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

/// Scratch 2.0 `SoundBank.drumNames`。
pub const DRUM_NAMES: &[&str] = &[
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

pub fn dispatch_sound(interp: &mut Interpreter, op: &str, block: &BlockRef) -> Value {
    match op {
        "playSound:" => {
            interp.prim_play_sound(block);
            Value::Null
        }
        "doPlaySoundAndWait" => {
            interp.prim_play_sound_until_done(block);
            Value::Null
        }
        "stopAllSounds" => {
            interp.sound_stop_generation += 1;
            Value::Null
        }
        "drum:duration:elapsed:from:" | "playDrum" => {
            interp.prim_play_drum(op, block);
            Value::Null
        }
        "rest:elapsed:from:" => {
            interp.prim_play_rest(block);
            Value::Null
        }
        "noteOn:duration:elapsed:from:" => {
            interp.prim_play_note(block);
            Value::Null
        }
        "instrument:" | "midiInstrument:" => {
            interp.prim_set_instrument(op, block);
            Value::Null
        }
        "changeVolumeBy:" => {
            if let Some(o) = interp.target_obj() {
                let cur = o.borrow().volume;
                let d = interp.numarg(block, 0);
                o.borrow_mut().set_volume(cur + d);
            }
            Value::Null
        }
        "setVolumeTo:" => {
            if let Some(o) = interp.target_obj() {
                let v = interp.numarg(block, 0);
                o.borrow_mut().set_volume(v);
            }
            Value::Null
        }
        "volume" => Value::Number(
            interp
                .target_obj()
                .map(|o| o.borrow().volume)
                .unwrap_or(0.0),
        ),
        "changeTempoBy:" => {
            let d = interp.numarg(block, 0);
            let bpm = interp.stage.borrow().tempo_bpm() + d;
            interp.stage.borrow_mut().set_tempo(bpm);
            Value::Null
        }
        "setTempoTo:" => {
            let v = interp.numarg(block, 0);
            interp.stage.borrow_mut().set_tempo(v);
            Value::Null
        }
        "tempo" => Value::Number(interp.stage.borrow().tempo_bpm()),
        _ => Value::Null,
    }
}

impl Interpreter {
    fn record_sound_event(&mut self, event: SoundEvent) {
        self.sound_events.push(event);
    }

    fn beats_to_seconds(&self, beats: f64) -> f64 {
        let bpm = self.stage.borrow().tempo_bpm();
        if bpm == 0.0 || bpm.is_nan() {
            0.0
        } else {
            beats * 60.0 / bpm
        }
    }

    pub fn prim_play_sound(&mut self, block: &BlockRef) {
        let key = self.arg(block, 0);
        let Some(target) = self.target_obj() else {
            return;
        };
        let (sound_name, duration_ms, target_name, volume) = {
            let ob = target.borrow();
            let Some(sound) = ob.find_sound(&key) else {
                return;
            };
            (
                sound.sound_name.clone(),
                sound.get_length_in_msec(),
                ob.obj_name.clone(),
                ob.volume,
            )
        };
        let start_ms = self.current_msecs;
        self.record_sound_event(SoundEvent {
            kind: "sound".to_string(),
            sound_name,
            target: target_name,
            start_ms,
            duration_ms,
            volume,
            instrument: 0,
            note: 0.0,
            drum: 0,
        });
    }

    pub fn prim_play_sound_until_done(&mut self, block: &BlockRef) {
        let first_time = self
            .active_thread()
            .map(|t| t.first_time)
            .unwrap_or(false);
        if first_time {
            let key = self.arg(block, 0);
            let Some(target) = self.target_obj() else {
                return;
            };
            let Some((sound_name, duration_ms, target_name, volume)) = ({
                let ob = target.borrow();
                ob.find_sound(&key).map(|sound| {
                    (
                        sound.sound_name.clone(),
                        sound.get_length_in_msec(),
                        ob.obj_name.clone(),
                        ob.volume,
                    )
                })
            }) else {
                return;
            };
            let now = self.current_msecs;
            self.record_sound_event(SoundEvent {
                kind: "sound".to_string(),
                sound_name,
                target: target_name,
                start_ms: now,
                duration_ms,
                volume,
                instrument: 0,
                note: 0.0,
                drum: 0,
            });
            if duration_ms <= 0.0 {
                // 立即结束：保持 firstTime=true，下一步直接前进。
                return;
            }
            let idx = self.active_idx.unwrap_or(0);
            if let Some(t) = self.threads.get_mut(idx) {
                t.tmp = now + duration_ms;
                t.sound_id = Some(1);
                t.first_time = false;
            }
            self.yielded = true;
        } else if self.check_timer() {
            let idx = self.active_idx.unwrap_or(0);
            if let Some(t) = self.threads.get_mut(idx) {
                t.sound_id = None;
            }
        }
    }

    pub fn prim_play_drum(&mut self, op: &str, block: &BlockRef) {
        let first_time = self
            .active_thread()
            .map(|t| t.first_time)
            .unwrap_or(false);
        if first_time {
            let Some(target) = self.target_obj() else {
                return;
            };
            let drum = super::as3_round(self.numarg(block, 0)) as i32;
            let is_old_op = op == "drum:duration:elapsed:from:";
            let beats = self.numarg(block, 1);
            let secs = self.beats_to_seconds(beats);
            let target_name = target.borrow().obj_name.clone();
            let volume = target.borrow().volume;
            let instrument = target.borrow().instrument;
            let now = self.current_msecs;
            self.record_sound_event(SoundEvent {
                kind: if is_old_op { "drum-loop" } else { "drum" }.to_string(),
                sound_name: DRUM_NAMES
                    .get((drum - 1).max(0) as usize)
                    .copied()
                    .unwrap_or("")
                    .to_string(),
                target: target_name,
                start_ms: now,
                duration_ms: secs * 1000.0,
                volume,
                instrument,
                note: 0.0,
                drum,
            });
            self.start_timer(secs);
        } else {
            self.check_timer();
        }
    }

    pub fn prim_play_rest(&mut self, block: &BlockRef) {
        let first_time = self
            .active_thread()
            .map(|t| t.first_time)
            .unwrap_or(false);
        if first_time {
            if self.target_obj().is_none() {
                return;
            }
            let beats = self.numarg(block, 0);
            let secs = self.beats_to_seconds(beats);
            self.start_timer(secs);
        } else {
            self.check_timer();
        }
    }

    pub fn prim_play_note(&mut self, block: &BlockRef) {
        let first_time = self
            .active_thread()
            .map(|t| t.first_time)
            .unwrap_or(false);
        if first_time {
            let Some(target) = self.target_obj() else {
                return;
            };
            let note = self.numarg(block, 0);
            let beats = self.numarg(block, 1);
            let secs = self.beats_to_seconds(beats);
            let target_name = target.borrow().obj_name.clone();
            let volume = target.borrow().volume;
            let instrument = target.borrow().instrument;
            let now = self.current_msecs;
            self.record_sound_event(SoundEvent {
                kind: "note".to_string(),
                sound_name: INSTRUMENT_NAMES
                    .get(instrument.max(0) as usize)
                    .copied()
                    .unwrap_or("")
                    .to_string(),
                target: target_name,
                start_ms: now,
                duration_ms: secs * 1000.0,
                volume,
                instrument,
                note,
                drum: 0,
            });
            self.start_timer(secs);
        } else {
            self.check_timer();
        }
    }

    pub fn prim_set_instrument(&mut self, op: &str, block: &BlockRef) {
        let mut idx = self.numarg(block, 0) - 1.0;
        if op == "midiInstrument:" {
            let i = idx.trunc();
            if i >= 0.0 && (i as usize) < INSTRUMENT_MAP.len() {
                idx = INSTRUMENT_MAP[i as usize] as f64 - 1.0;
            } else {
                // AS3 `undefined - 1` -> NaN -> int(NaN) = 0
                idx = 0.0;
            }
        }
        let max_idx = (INSTRUMENT_NAMES.len() - 1) as f64;
        let clamped = if idx.is_nan() {
            0.0
        } else {
            idx.max(0.0).min(max_idx)
        };
        // 与原版一致：`primSetInstrument` 直接写入 `target.instrument`（0 基）。
        if let Some(o) = self.target_obj() {
            o.borrow_mut().instrument = clamped as i32;
        }
    }
}
