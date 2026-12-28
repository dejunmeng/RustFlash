//! `primitives/MidiPrims.as` 的 Rust 移植。
//!
//! 原版通过扩展 socket 调 `Midi` 扩展；本 crate 将调用记录到 `sound_events`
//! 并通过 `extension_state` 暴露 `midiTime`。

use crate::blocks::BlockRef;
use crate::interpreter::Interpreter;
use crate::scratch::sound::SoundEvent;
use crate::value::Value;

pub fn dispatch_midi(interp: &mut Interpreter, op: &str, block: &BlockRef) -> Value {
    match op {
        "midiController" | "midiNoteOn" | "midiNoteOff" | "midiPitchBend" | "midiProgram"
        | "midiPlayNote" | "midiReset" | "midiUseJavaSynth" => {
            let args: Vec<f64> = (0..block.borrow().args.len())
                .map(|i| interp.numarg(block, i))
                .collect();
            let (cmd, kind) = match op {
                "midiController" => ("controller", "midi:controller"),
                "midiNoteOn" => ("noteOn", "midi:noteOn"),
                "midiNoteOff" => ("noteOff", "midi:noteOff"),
                "midiPitchBend" => ("pitchBend", "midi:pitchBend"),
                "midiProgram" => ("program", "midi:program"),
                "midiPlayNote" => ("playNote", "midi:playNote"),
                "midiReset" => ("midiReset", "midi:midiReset"),
                _ => ("useJavaSynth", "midi:useJavaSynth"),
            };
            let now = interp.current_msecs;
            let target_name = interp
                .target_obj()
                .map(|o| o.borrow().obj_name.clone())
                .unwrap_or_default();
            let volume = interp.target_obj().map(|o| o.borrow().volume).unwrap_or(0.0);
            interp.sound_events.push(SoundEvent {
                kind: kind.to_string(),
                sound_name: cmd.to_string(),
                target: target_name,
                start_ms: now,
                duration_ms: 0.0,
                volume,
                instrument: args.first().copied().unwrap_or(0.0) as i32,
                note: args.first().copied().unwrap_or(0.0),
                drum: args.get(1).copied().unwrap_or(0.0) as i32,
            });
            // `midiPlayNote` 原版会等到扩展回复；没有扩展时 call 返回 <0，
            // 原版直接返回，不阻塞、也不改变 firstTime。
            Value::Null
        }
        "midiTime" => Value::Number(interp.get_state_var("Midi", "time", 0.0)),
        _ => Value::Null,
    }
}
