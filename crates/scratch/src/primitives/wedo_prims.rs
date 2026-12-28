//! `primitives/WeDoPrims.as` 的 Rust 移植（状态通过 `extension_state` 模拟）。

use crate::blocks::BlockRef;
use crate::interpreter::Interpreter;
use crate::value::Value;

pub fn dispatch_wedo(interp: &mut Interpreter, op: &str, block: &BlockRef) -> Value {
    match op {
        "allMotorsOff" => {
            interp.wedo_all_motors_off();
            Value::Null
        }
        "allMotorsOn" => {
            interp.wedo_all_motors_on();
            Value::Null
        }
        "motorOnFor:elapsed:from:" => {
            interp.prim_motor_on_for(block);
            Value::Null
        }
        "setMotorDirection:" => {
            let v = interp.arg(block, 0).to_string_value();
            let d = match v.as_str() {
                "this way" => 1.0,
                "that way" => -1.0,
                "reverse" => 0.0,
                _ => return Value::Null,
            };
            interp.set_state_var("WeDo", "motor0_direction", d);
            interp.set_state_var("WeDo", "motor1_direction", d);
            Value::Null
        }
        "startMotorPower:" => {
            let power = interp.numarg(block, 0);
            interp.set_state_var("WeDo", "motor0_power", power);
            interp.set_state_var("WeDo", "motor1_power", power);
            interp.wedo_all_motors_on();
            Value::Null
        }
        "wedoDistance" => Value::Number(interp.get_sensor("distance")),
        "wedoTilt" => Value::Number(interp.get_sensor("tilt")),
        _ => Value::Null,
    }
}

impl Interpreter {
    pub fn wedo_all_motors_on(&mut self) {
        self.set_state_var("WeDo", "motor0", 1.0);
        self.set_state_var("WeDo", "motor1", 1.0);
    }

    pub fn wedo_all_motors_off(&mut self) {
        self.set_state_var("WeDo", "motor0", 0.0);
        self.set_state_var("WeDo", "motor1", 0.0);
    }

    fn prim_motor_on_for(&mut self, block: &BlockRef) {
        let first_time = self
            .active_thread()
            .map(|t| t.first_time)
            .unwrap_or(false);
        if first_time {
            self.wedo_all_motors_on();
            let secs = self.numarg(block, 0);
            self.start_timer(secs);
        } else if self.check_timer() {
            self.wedo_all_motors_off();
        }
    }
}
