//! `primitives/` 目录：Scratch 2.0 全部积木原语（对应 AS3 各 `*Prims.as`）。
//!
//! 原版通过 `Dictionary` 把 op 映射到闭包；Rust 侧集中在本文件的
//! [`dispatch`] 按 op 字符串分派到各子模块的 `impl Interpreter` 方法。
//! 未实现的 op 返回 `Value::Null`（等价于原版 `primNoop`）。

pub mod list_prims;
pub mod looks_prims;
pub mod midi_prims;
pub mod motion_and_pen_prims;
pub mod primitives;
pub mod sensing_prims;
pub mod sound_prims;
pub mod video_motion_prims;
pub mod wedo_prims;

use crate::blocks::BlockRef;
use crate::interpreter::Interpreter;
use crate::specs;
use crate::value::Value;

/// JavaScript/AS3 `Math.round`：.5 向 +∞ 取整（与 Rust `f64::round` 的
/// 远离零取整在负数上不同）。
pub fn as3_round(v: f64) -> f64 {
    if v.is_nan() || v.is_infinite() {
        v
    } else {
        (v + 0.5).floor()
    }
}

/// 所有已实现的 op 列表（供 `Interpreter.isImplemented` 与文档核对）。
pub const IMPLEMENTED_OPS: &[&str] = &[
    "whenGreenFlag",
    "whenKeyPressed",
    "whenClicked",
    "whenSceneStarts",
    "whenIReceive",
    "whenCloned",
    "wait:elapsed:from:",
    "doForever",
    "doForeverIf",
    "doRepeat",
    "doForLoop",
    "doIf",
    "doIfElse",
    "doWaitUntil",
    "doWhile",
    "doUntil",
    "doReturn",
    "stopAll",
    "stopScripts",
    "warpSpeed",
    "broadcast:",
    "doBroadcastAndWait",
    "call",
    "readVariable",
    "setVariable:to:",
    "changeVariableBy:",
    "getParam",
    "NOOP",
    "COUNT",
    "INCR_COUNT",
    "CLR_COUNT",
    "createCloneOf",
    "deleteClone",
    "+",
    "-",
    "*",
    "/",
    "randomFrom:to:",
    "<",
    "=",
    ">",
    "&",
    "|",
    "not",
    "abs",
    "sqrt",
    "concatenate:with:",
    "letter:of:",
    "stringLength:",
    "%",
    "rounded",
    "computeFunction:of:",
    "append:toList:",
    "deleteLine:ofList:",
    "insert:at:ofList:",
    "setLine:ofList:to:",
    "getLine:ofList:",
    "lineCountOfList:",
    "list:contains:",
    "contentsOfList:",
    "forward:",
    "turnRight:",
    "turnLeft:",
    "heading:",
    "pointTowards:",
    "gotoX:y:",
    "gotoSpriteOrMouse:",
    "glideSecs:toX:y:elapsed:from:",
    "changeXposBy:",
    "xpos:",
    "changeYposBy:",
    "ypos:",
    "bounceOffEdge",
    "xpos",
    "ypos",
    "heading",
    "clearPenTrails",
    "putPenDown",
    "putPenUp",
    "penColor:",
    "setPenHueTo:",
    "changePenHueBy:",
    "setPenShadeTo:",
    "changePenShadeBy:",
    "penSize:",
    "changePenSizeBy:",
    "stampCostume",
    "lookLike:",
    "nextCostume",
    "costumeIndex",
    "costumeName",
    "showBackground:",
    "nextBackground",
    "backgroundIndex",
    "sceneName",
    "switchScene",
    "nextScene",
    "startScene",
    "startSceneAndWait",
    "say:duration:elapsed:from:",
    "say:",
    "think:duration:elapsed:from:",
    "think:",
    "changeGraphicEffect:by:",
    "setGraphicEffect:to:",
    "filterReset",
    "changeSizeBy:",
    "setSizeTo:",
    "scale",
    "show",
    "hide",
    "hideAll",
    "comeToFront",
    "goBackByLayers:",
    "setVideoState",
    "setVideoTransparency",
    "scrollAlign",
    "scrollRight",
    "scrollUp",
    "xScroll",
    "yScroll",
    "touching:",
    "touchingColor:",
    "color:sees:",
    "doAsk",
    "answer",
    "mousePressed",
    "mouseX",
    "mouseY",
    "timer",
    "timerReset",
    "keyPressed:",
    "distanceTo:",
    "getAttribute:of:",
    "getUserId",
    "soundLevel",
    "isLoud",
    "timestamp",
    "timeAndDate",
    "sensor:",
    "sensorPressed:",
    "showVariable:",
    "hideVariable:",
    "playSound:",
    "doPlaySoundAndWait",
    "stopAllSounds",
    "drum:duration:elapsed:from:",
    "playDrum",
    "rest:elapsed:from:",
    "noteOn:duration:elapsed:from:",
    "midiInstrument:",
    "instrument:",
    "changeVolumeBy:",
    "setVolumeTo:",
    "volume",
    "changeTempoBy:",
    "setTempoTo:",
    "tempo",
    "midiController",
    "midiNoteOn",
    "midiNoteOff",
    "midiPitchBend",
    "midiProgram",
    "midiPlayNote",
    "midiNoteOn",
    "midiReset",
    "midiUseJavaSynth",
    "midiTime",
    "senseVideoMotion",
    "allMotorsOff",
    "allMotorsOn",
    "motorOnFor:elapsed:from:",
    "setMotorDirection:",
    "startMotorPower:",
    "wedoDistance",
    "wedoTilt",
];

pub fn is_implemented(op: &str) -> bool {
    IMPLEMENTED_OPS.contains(&op)
}

/// 执行一个积木（命令或 reporter），返回该积木的求值结果。
pub fn dispatch(interp: &mut Interpreter, block: &BlockRef) -> Value {
    let op = block.borrow().op.clone();
    match op.as_str() {
        // ---- 控制类（Interpreter.as 内置原语）----
        "whenGreenFlag" | "whenKeyPressed" | "whenClicked" | "whenSceneStarts"
        | "whenIReceive" | "whenCloned" | "NOOP" => Value::Null,
        "wait:elapsed:from:" => {
            interp.prim_wait(block);
            Value::Null
        }
        "doForever" => {
            let sub = block.borrow().sub_stack1.clone();
            interp.start_cmd_list(sub, true, None);
            Value::Null
        }
        "doRepeat" => {
            interp.prim_repeat(block);
            Value::Null
        }
        "doForeverIf" => {
            if interp.arg(block, 0).is_truthy() {
                let sub = block.borrow().sub_stack1.clone();
                interp.start_cmd_list(sub, true, None);
            } else {
                interp.do_yield();
            }
            Value::Null
        }
        "doIf" => {
            if interp.arg(block, 0).is_truthy() {
                let sub = block.borrow().sub_stack1.clone();
                interp.start_cmd_list(sub, false, None);
            }
            Value::Null
        }
        "doIfElse" => {
            let cond = interp.arg(block, 0).is_truthy();
            let sub = if cond {
                block.borrow().sub_stack1.clone()
            } else {
                block.borrow().sub_stack2.clone()
            };
            interp.start_cmd_list(sub, false, None);
            Value::Null
        }
        "doWaitUntil" => {
            if !interp.arg(block, 0).is_truthy() {
                interp.do_yield();
            }
            Value::Null
        }
        "doWhile" => {
            if interp.arg(block, 0).is_truthy() {
                let sub = block.borrow().sub_stack1.clone();
                interp.start_cmd_list(sub, true, None);
            }
            Value::Null
        }
        "doUntil" => {
            if !interp.arg(block, 0).is_truthy() {
                let sub = block.borrow().sub_stack1.clone();
                interp.start_cmd_list(sub, true, None);
            }
            Value::Null
        }
        "doForLoop" => {
            interp.prim_for_loop(block);
            Value::Null
        }
        "doReturn" => {
            interp.prim_return(block);
            Value::Null
        }
        "stopAll" => {
            interp.stop_all();
            interp.do_yield();
            Value::Null
        }
        "stopScripts" => {
            interp.prim_stop(block);
            Value::Null
        }
        "warpSpeed" => {
            if let Some(sub) = block.borrow().sub_stack1.clone() {
                interp.start_cmd_list(Some(sub), false, None);
            }
            Value::Null
        }
        "broadcast:" => {
            let msg = interp.arg(block, 0).to_string_value();
            interp.broadcast(&msg, false);
            Value::Null
        }
        "doBroadcastAndWait" => {
            let msg = interp.arg(block, 0).to_string_value();
            interp.broadcast(&msg, true);
            Value::Null
        }
        specs::CALL => {
            interp.prim_call(block);
            Value::Null
        }
        specs::GET_VAR => {
            let name = block.borrow().spec.clone();
            let target = match interp.target_obj() {
                Some(t) => t,
                None => return Value::Number(0.0),
            };
            interp.get_var(&target, &name)
        }
        specs::SET_VAR => {
            let name = interp.arg(block, 0).to_string_value();
            let value = interp.arg(block, 1);
            if let Some(target) = interp.target_obj() {
                interp.set_var(&target, &name, value);
            }
            Value::Null
        }
        specs::CHANGE_VAR => {
            let name = interp.arg(block, 0).to_string_value();
            let delta = interp.numarg(block, 1);
            if let Some(target) = interp.target_obj() {
                interp.change_var(&target, &name, delta);
            }
            Value::Null
        }
        specs::GET_PARAM => interp.prim_get_param(block),

        // ---- 运算类（Primitives.as）----
        "+" => Value::Number(interp.numarg(block, 0) + interp.numarg(block, 1)),
        "-" => Value::Number(interp.numarg(block, 0) - interp.numarg(block, 1)),
        "*" => Value::Number(interp.numarg(block, 0) * interp.numarg(block, 1)),
        "/" => Value::Number(interp.numarg(block, 0) / interp.numarg(block, 1)),
        "<" => Value::Bool(
            Value::compare(&interp.arg(block, 0), &interp.arg(block, 1)) < 0,
        ),
        "=" => Value::Bool(
            Value::compare(&interp.arg(block, 0), &interp.arg(block, 1)) == 0,
        ),
        ">" => Value::Bool(
            Value::compare(&interp.arg(block, 0), &interp.arg(block, 1)) > 0,
        ),
        "&" => {
            // AS3 `arg0 && arg1`：真值判断且短路
            if !interp.arg(block, 0).is_truthy() {
                Value::Bool(false)
            } else {
                Value::Bool(interp.arg(block, 1).is_truthy())
            }
        }
        "|" => {
            if interp.arg(block, 0).is_truthy() {
                Value::Bool(true)
            } else {
                Value::Bool(interp.arg(block, 1).is_truthy())
            }
        }
        "not" => Value::Bool(!interp.arg(block, 0).is_truthy()),
        "abs" => Value::Number(interp.numarg(block, 0).abs()),
        "sqrt" => Value::Number(interp.numarg(block, 0).sqrt()),
        "concatenate:with:" => {
            let a = interp.arg(block, 0).to_string_value();
            let b = interp.arg(block, 1).to_string_value();
            Value::String(format!("{}{}", a, b))
        }
        "letter:of:" => interp.prim_letter_of(block),
        "stringLength:" => Value::Number(utf16_len(&interp.arg(block, 0).to_string_value()) as f64),
        "%" => interp.prim_modulo(block),
        "rounded" => Value::Number(as3_round(interp.numarg(block, 0))),
        "computeFunction:of:" => interp.prim_math_function(block),
        "randomFrom:to:" => interp.prim_random(block),
        "createCloneOf" => {
            interp.prim_create_clone_of(block);
            Value::Null
        }
        "deleteClone" => {
            interp.prim_delete_clone(block);
            Value::Null
        }
        "COUNT" => Value::Number(interp.counter as f64),
        "INCR_COUNT" => {
            interp.counter = interp.counter.wrapping_add(1);
            Value::Null
        }
        "CLR_COUNT" => {
            interp.counter = 0;
            Value::Null
        }

        // ---- 列表 / 外观 / 运动 / 侦测 / 声音 / 扩展 ----
        "contentsOfList:" | "append:toList:" | "deleteLine:ofList:" | "insert:at:ofList:"
        | "setLine:ofList:to:" | "getLine:ofList:" | "lineCountOfList:" | "list:contains:" => {
            interp.dispatch_list(&op, block)
        }
        "lookLike:" | "nextCostume" | "costumeIndex" | "costumeName" | "showBackground:"
        | "nextBackground" | "backgroundIndex" | "sceneName" | "switchScene" | "nextScene"
        | "startScene" | "startSceneAndWait" | "say:duration:elapsed:from:" | "say:"
        | "think:duration:elapsed:from:" | "think:" | "changeGraphicEffect:by:"
        | "setGraphicEffect:to:" | "filterReset" | "changeSizeBy:" | "setSizeTo:" | "scale"
        | "show" | "hide" | "hideAll" | "comeToFront" | "goBackByLayers:" | "setVideoState"
        | "setVideoTransparency" | "scrollAlign" | "scrollRight" | "scrollUp" | "xScroll"
        | "yScroll" => interp.dispatch_looks(&op, block),
        "forward:" | "turnRight:" | "turnLeft:" | "heading:" | "pointTowards:" | "gotoX:y:"
        | "gotoSpriteOrMouse:" | "glideSecs:toX:y:elapsed:from:" | "changeXposBy:" | "xpos:"
        | "changeYposBy:" | "ypos:" | "bounceOffEdge" | "xpos" | "ypos" | "heading"
        | "clearPenTrails" | "putPenDown" | "putPenUp" | "penColor:" | "setPenHueTo:"
        | "changePenHueBy:" | "setPenShadeTo:" | "changePenShadeBy:" | "penSize:"
        | "changePenSizeBy:" | "stampCostume" => interp.dispatch_motion_and_pen(&op, block),
        "touching:" | "touchingColor:" | "color:sees:" | "doAsk" | "answer" | "mousePressed"
        | "mouseX" | "mouseY" | "timer" | "timerReset" | "keyPressed:" | "distanceTo:"
        | "getAttribute:of:" | "getUserId" | "soundLevel" | "isLoud" | "timestamp"
        | "timeAndDate" | "sensor:" | "sensorPressed:" | "showVariable:" | "hideVariable:" => {
            interp.dispatch_sensing(&op, block)
        }
        "playSound:" | "doPlaySoundAndWait" | "stopAllSounds" | "drum:duration:elapsed:from:"
        | "playDrum" | "rest:elapsed:from:" | "noteOn:duration:elapsed:from:"
        | "midiInstrument:" | "instrument:" | "changeVolumeBy:" | "setVolumeTo:" | "volume"
        | "changeTempoBy:" | "setTempoTo:" | "tempo" => interp.dispatch_sound(&op, block),
        "midiController" | "midiNoteOn" | "midiNoteOff" | "midiPitchBend" | "midiProgram"
        | "midiPlayNote" | "midiReset" | "midiUseJavaSynth" | "midiTime" => {
            interp.dispatch_midi(&op, block)
        }
        "senseVideoMotion" => interp.dispatch_video_motion(&op, block),
        "allMotorsOff" | "allMotorsOn" | "motorOnFor:elapsed:from:" | "setMotorDirection:"
        | "startMotorPower:" | "wedoDistance" | "wedoTilt" => interp.dispatch_wedo(&op, block),
        _ => Value::Null,
    }
}

pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// AS3 `String.charAt(idx)`（按 UTF-16 码元；越界返回空串）。
pub fn utf16_char_at(s: &str, idx: i64) -> String {
    if idx < 0 {
        return String::new();
    }
    let units: Vec<u16> = s.encode_utf16().collect();
    match units.get(idx as usize) {
        Some(&u) => char::from_u32(u as u32)
            .map(|c| c.to_string())
            .unwrap_or_else(|| String::new()),
        None => String::new(),
    }
}
