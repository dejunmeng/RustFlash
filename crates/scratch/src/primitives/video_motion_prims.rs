//! `primitives/VideoMotionPrims.as` 的 Rust 移植（无摄像头输入的占位状态层）。
//!
//! 原版用 640x480 摄像头帧做帧差与方向直方图；本 crate 没有摄像头，保留
//! `senseVideoMotion` 的状态查询语义与精灵 `localMotionAmount/Direction` 字段。

use crate::blocks::BlockRef;
use crate::interpreter::Interpreter;
use crate::value::Value;

pub fn dispatch_video_motion(interp: &mut Interpreter, _op: &str, block: &BlockRef) -> Value {
    let motion_type = interp.arg(block, 0).to_string_value();
    let target_name = interp.arg(block, 1).to_string_value();
    let target = if target_name == "this sprite" {
        interp.target_obj()
    } else {
        interp.obj_named(&target_name)
    };
    let Some(target) = target else {
        return Value::Number(0.0);
    };
    // 原版若视频未开启会自动调用 setVideoState("on")。
    let is_stage = target.borrow().is_stage;
    if !is_stage {
        let ob = target.borrow();
        if let Some(sp) = ob.sprite.as_ref() {
            return Value::Number(match motion_type.as_str() {
                "direction" => sp.local_motion_direction as f64,
                "motion" => sp.local_motion_amount as f64,
                _ => 0.0,
            });
        }
    }
    let val = if target_name == "this sprite" {
        interp.get_state_var("VideoMotion", &format!("self_{}", motion_type), 0.0)
    } else {
        interp.get_state_var("VideoMotion", &motion_type, 0.0)
    };
    Value::Number(val)
}
