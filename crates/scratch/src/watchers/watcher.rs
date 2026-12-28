//! `Watcher.as` 的 Rust 移植（变量/传感器/reporter 监视器）。
//!
//! 文本测量采用 [`crate::watchers::approx_text_width`] 的确定性近似；
//! `WatcherReadout` / `WatcherFrame` 的几何状态完整保留以便布局测试。

use crate::blocks::{Arg, Block, BlockArg, BlockRef};
use crate::interpreter::Interpreter;
use crate::json::Json;
use crate::primitives::as3_round;
use crate::specs;
use crate::value::{string_to_number, Value};
use crate::watchers::{approx_text_height, approx_text_width, WatcherReadout};
use std::cell::RefCell;
use std::rc::Rc;

pub const NORMAL_MODE: i32 = 1;
pub const LARGE_MODE: i32 = 2;
pub const SLIDER_MODE: i32 = 3;
pub const TEXT_MODE: i32 = 4;
pub const PRECISION: f64 = 1000.0;

/// `Watcher.menu()` 的条目动作（供 UI 层调用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatcherMenuAction {
    NormalReadout,
    LargeReadout,
    Slider,
    SetSliderMinMax,
    Hide,
}

#[derive(Clone, Debug)]
pub struct Watcher {
    pub target_name: Option<String>,
    pub cmd: String,
    pub param: Option<String>,
    pub mode: i32,
    pub frame: crate::watchers::WatcherFrame,
    pub readout: WatcherReadout,
    pub label: String,
    pub label_width: i32,
    pub label_height: i32,
    pub label_x: i32,
    pub label_y: i32,
    pub label_visible: bool,
    pub frame_visible: bool,
    pub readout_x: i32,
    pub readout_y: i32,
    pub slider_visible: bool,
    pub knob_visible: bool,
    pub slider_x: i32,
    pub slider_y: i32,
    pub slider_width: i32,
    pub knob_x: f64,
    pub knob_y: f64,
    /// 原版 `lastValue:Object`（首次 step 前没有值）。
    pub last_value: Option<Value>,
    pub slider_min: f64,
    pub slider_max: f64,
    pub is_discrete: bool,
    pub mouse_moved: bool,
    pub x: f64,
    pub y: f64,
    pub visible: bool,
}

impl Default for Watcher {
    fn default() -> Self {
        Self::new()
    }
}

impl Watcher {
    pub const NORMAL_MODE: i32 = NORMAL_MODE;
    pub const LARGE_MODE: i32 = LARGE_MODE;
    pub const SLIDER_MODE: i32 = SLIDER_MODE;
    pub const TEXT_MODE: i32 = TEXT_MODE;

    /// 对应 `new Watcher()`。
    pub fn new() -> Self {
        let mut w = Self {
            target_name: None,
            cmd: String::new(),
            param: None,
            mode: NORMAL_MODE,
            frame: crate::watchers::WatcherFrame::new(9736593, 12698823, 8, false, 1),
            readout: WatcherReadout::new(),
            label: String::new(),
            label_width: 5,
            label_height: 0,
            label_x: 4,
            label_y: 2,
            label_visible: true,
            frame_visible: true,
            readout_x: 0,
            readout_y: 3,
            slider_visible: false,
            knob_visible: false,
            slider_x: 0,
            slider_y: 0,
            slider_width: 0,
            knob_x: 0.0,
            knob_y: 0.0,
            last_value: None,
            slider_min: 0.0,
            slider_max: 100.0,
            is_discrete: true,
            mouse_moved: false,
            x: 0.0,
            y: 0.0,
            visible: true,
        };
        // addLabel：text="" -> width=textWidth+5=5；height=textHeight+5。
        w.label_width = 5;
        w.label_height = approx_text_height(11) + 5;
        w
    }

    /// 对应 `initWatcher(target, cmd, param, color, label)`。
    pub fn init_watcher(
        &mut self,
        target_name: Option<String>,
        cmd: &str,
        param: Option<String>,
        color: i32,
        label: &str,
    ) {
        self.target_name = target_name;
        self.cmd = cmd.to_string();
        self.param = param;
        self.mode = NORMAL_MODE;
        self.set_color(color);
        self.set_label(label);
    }

    /// 对应 `initForVar(target, param)`。
    ///
    /// 原版 `playerOnlyMode ? 15955485 : Specs.variableColor`；本 crate 无
    /// playerOnlyMode 开关，使用 `Specs::VARIABLE_COLOR`。
    pub fn init_for_var(&mut self, target_name: &str, var_name: &str, target_is_stage: bool) {
        self.target_name = Some(target_name.to_string());
        self.cmd = "getVar:".to_string();
        self.param = Some(var_name.to_string());
        self.mode = NORMAL_MODE;
        self.set_color(specs::VARIABLE_COLOR);
        let label = if target_is_stage {
            var_name.to_string()
        } else {
            format!("{} {}", target_name, var_name)
        };
        self.set_label(&label);
    }

    pub fn param_str(&self) -> &str {
        self.param.as_deref().unwrap_or("")
    }

    pub fn is_var_watcher_for(&self, target_name: &str, param: &str) -> bool {
        self.cmd == "getVar:"
            && self.target_name.as_deref() == Some(target_name)
            && self.param.as_deref() == Some(param)
    }

    pub fn is_reporter_watcher(&self, target_name: &str, cmd: &str, param: Option<&str>) -> bool {
        self.target_name.as_deref() == Some(target_name)
            && self.cmd == cmd
            && self.param.as_deref() == param
    }

    pub fn set_mode(&mut self, mode: i32) {
        self.mode = mode;
        self.readout.be_large(mode == LARGE_MODE);
        self.fix_layout();
    }

    pub fn set_color(&mut self, color: i32) {
        self.readout.set_color(color);
    }

    /// 对应 `setSliderMinMax(param1, param2, param3)`。
    pub fn set_slider_min_max(&mut self, min: f64, max: f64, third: f64) {
        self.slider_min = min;
        self.slider_max = max;
        self.is_discrete = as3_int_to_f64(min) == min
            && as3_int_to_f64(max) == max
            && as3_int_to_f64(third) == third;
    }

    /// 对应 `step(runtime)`。
    pub fn step(&mut self, interp: &mut Interpreter) {
        let value = self.get_value(interp);
        let changed = self
            .last_value
            .as_ref()
            .map_or(true, |old| !old.equals(&value));
        if changed {
            self.show_value(&value);
            interp.redraw();
        }
        self.last_value = Some(value);
        if self.cmd == "getVar:" {
            let target_is_stage = self
                .target_name
                .as_ref()
                .and_then(|n| interp.obj_named(n))
                .map(|o| o.borrow().is_stage)
                .unwrap_or(false);
            let target_name = self.target_name.clone().unwrap_or_default();
            let p = self.param_str().to_string();
            let label = if target_is_stage {
                p
            } else {
                format!("{} {}", target_name, p)
            };
            self.set_label(&label);
        }
    }

    /// 对应 `showValue`。
    pub fn show_value(&mut self, value: &Value) {
        let mut shown = value.clone();
        if let Value::Number(n) = shown {
            if n.abs() > 0.001 {
                shown = Value::Number(as3_round(n * PRECISION) / PRECISION);
            }
        }
        self.readout.set_contents(&shown.to_string_value());
        self.fix_layout();
    }

    /// 对应 `getValue(runtime)`（原版为 private；这里公开便于测试/宿主）。
    pub fn get_value(&self, interp: &mut Interpreter) -> Value {
        let Some(target_name) = self.target_name.as_ref() else {
            return Value::String(String::new());
        };
        let Some(target) = interp.obj_named(target_name) else {
            return Value::String(String::new());
        };
        let is_var = self.cmd == "getVar:";
        if is_var {
            let param = self.param_str().to_string();
            let v = interp.lookup_var(&target, &param);
            return match v {
                Some(val) => val,
                None => Value::String(format!("unknown var: {}", param)),
            };
        }
        let is_sprite = {
            let ob = target.borrow();
            ob.is_sprite()
        };
        if is_sprite {
            let sprite = target.borrow();
            let sd = sprite.sprite.as_ref();
            match self.cmd.as_str() {
                "costumeIndex" => {
                    return Value::Number(sprite.costume_number() as f64);
                }
                "xpos" => {
                    return Value::Number(sd.map(|s| s.scratch_x).unwrap_or(0.0));
                }
                "ypos" => {
                    return Value::Number(sd.map(|s| s.scratch_y).unwrap_or(0.0));
                }
                "heading" => {
                    return Value::Number(sd.map(|s| s.direction).unwrap_or(90.0));
                }
                "scale" => {
                    return Value::Number(sd.map(|s| s.get_size()).unwrap_or(100.0));
                }
                _ => {}
            }
        }
        match self.cmd.as_str() {
            "backgroundIndex" => {
                Value::Number(interp.stage.borrow().costume_number() as f64)
            }
            "sceneName" => {
                let name = interp
                    .stage
                    .borrow()
                    .current_costume()
                    .map(|c| c.costume_name.clone())
                    .unwrap_or_default();
                Value::String(name)
            }
            "tempo" => {
                let bpm = interp
                    .stage
                    .borrow()
                    .stage
                    .as_ref()
                    .map(|s| s.tempo_bpm)
                    .unwrap_or(60.0);
                Value::Number(bpm)
            }
            "volume" => Value::Number(target.borrow().volume),
            "answer" => Value::String(interp.last_answer.clone()),
            "timer" => Value::Number(as3_round(10.0 * interp.timer()) / 10.0),
            "soundLevel" => Value::Number(interp.sound_level() as f64),
            "isLoud" => Value::Bool(interp.is_loud()),
            "sensor:" => Value::Number(interp.get_sensor(self.param_str())),
            "sensorPressed:" => Value::Bool(interp.get_boolean_sensor(self.param_str())),
            "senseVideoMotion" => {
                let param = self.param_str().to_string();
                let parts: Vec<&str> = param.split(',').collect();
                if parts.len() < 2 {
                    return Value::Number(0.0);
                }
                let block = make_video_motion_block(&parts);
                crate::primitives::video_motion_prims::dispatch_video_motion(
                    interp,
                    &self.cmd,
                    &block,
                )
            }
            "timeAndDate" => interp.get_time_string(self.param_str()),
            "xScroll" => {
                let v = interp
                    .stage
                    .borrow()
                    .stage
                    .as_ref()
                    .map(|s| s.x_scroll)
                    .unwrap_or(0.0);
                Value::Number(v)
            }
            "yScroll" => {
                let v = interp
                    .stage
                    .borrow()
                    .stage
                    .as_ref()
                    .map(|s| s.y_scroll)
                    .unwrap_or(0.0);
                Value::Number(v)
            }
            _ => Value::String(format!("unknown: {}", self.cmd)),
        }
    }

    pub fn set_label(&mut self, text: &str) {
        if !self.label_visible || self.label == text {
            return;
        }
        self.label = text.to_string();
        self.label_width = approx_text_width(text, 11, true) + 5;
        self.label_height = approx_text_height(11) + 5;
        self.fix_layout();
    }

    pub fn fix_layout(&mut self) {
        self.adjust_readout_size();
        if self.mode == LARGE_MODE {
            self.label_visible = false;
            self.frame_visible = false;
            self.readout_x = 0;
            self.readout_y = 3;
        } else {
            self.label_visible = true;
            self.frame_visible = true;
            self.readout_x = self.label_width + 8;
            self.readout_y = 3;
        }
        if self.mode == SLIDER_MODE {
            self.knob_visible = true;
            self.slider_visible = true;
            self.slider_x = 6;
            self.slider_y = 22;
            self.slider_width = (self.frame.w - 12).max(0);
            self.set_knob_position();
        } else {
            self.knob_visible = false;
            self.slider_visible = false;
        }
    }

    pub fn adjust_readout_size(&mut self) {
        self.frame.w = self.label_width + self.readout.width() + 15;
        self.frame.h = if self.mode == NORMAL_MODE { 21 } else { 31 };
        let (w, h) = (self.frame.w, self.frame.h);
        self.frame.set_width_height(w, h);
    }

    pub fn set_knob_position(&mut self) {
        let cur = string_to_number(&self.readout.contents);
        let mut t = (cur - self.slider_min) / (self.slider_max - self.slider_min);
        if !t.is_nan() {
            t = t.max(0.0).min(1.0);
        }
        let pos = as3_round(t * (self.slider_width as f64 - 10.0));
        self.knob_x = self.slider_x as f64 + pos;
        self.knob_y = self.slider_y as f64 - 3.0;
    }

    /// 对应 `doubleClick`：只在 editMode 下切换模式。
    pub fn double_click(&mut self, edit_mode: bool) {
        if !edit_mode {
            return;
        }
        let mut mode = self.mode + 1;
        if self.cmd == "getVar:" {
            if mode > 3 {
                mode = 1;
            }
        } else if mode > 2 {
            mode = 1;
        }
        self.set_mode(mode);
    }

    /// 对应 `menu()`：返回可用菜单项（实际弹出由 UI 层处理）。
    pub fn menu_items(&self, edit_mode: bool) -> Vec<WatcherMenuAction> {
        if !edit_mode {
            return Vec::new();
        }
        let mut out = vec![
            WatcherMenuAction::NormalReadout,
            WatcherMenuAction::LargeReadout,
        ];
        if self.cmd == "getVar:" {
            out.push(WatcherMenuAction::Slider);
            if self.mode == SLIDER_MODE {
                out.push(WatcherMenuAction::SetSliderMinMax);
            }
        }
        out.push(WatcherMenuAction::Hide);
        out
    }

    /// 对应菜单选择：返回值表示是否触发 UI 更新（隐藏等）。
    pub fn menu_action(&mut self, action: WatcherMenuAction) {
        match action {
            WatcherMenuAction::NormalReadout => self.set_mode(NORMAL_MODE),
            WatcherMenuAction::LargeReadout => self.set_mode(LARGE_MODE),
            WatcherMenuAction::Slider => self.set_mode(SLIDER_MODE),
            WatcherMenuAction::SetSliderMinMax => {}
            WatcherMenuAction::Hide => self.visible = false,
        }
    }

    /// 对应 `sliderMinMaxDialog` 的确认回调（文本形式输入）。
    pub fn apply_slider_min_max_text(
        &mut self,
        min_text: &str,
        max_text: &str,
        interp: &mut Interpreter,
    ) -> bool {
        let a = string_to_number(min_text);
        let b = string_to_number(max_text);
        if a.is_nan() || b.is_nan() {
            return false;
        }
        self.slider_min = a.min(b);
        self.slider_max = a.max(b);
        self.is_discrete = !min_text.contains('.') && !max_text.contains('.');
        self.set_slider_value(self.slider_min, interp);
        true
    }

    pub fn drag_begin(&mut self) {
        self.mouse_moved = false;
    }

    /// 对应 `dragMove`：`local_x` 是相对监视器原点的指针 x。
    pub fn drag_move(&mut self, local_x: f64, interp: &mut Interpreter) {
        let x = local_x - self.slider_x as f64 - 4.0;
        let denom = (self.slider_width as f64 - 10.0).max(f64::MIN_POSITIVE);
        let value = x / denom * (self.slider_max - self.slider_min) + self.slider_min;
        self.set_slider_value(value, interp);
        self.mouse_moved = true;
    }

    pub fn drag_end(&mut self, local_x: f64, interp: &mut Interpreter) {
        if !self.mouse_moved {
            self.click_at(local_x, interp);
        }
    }

    pub fn click_at(&mut self, x: f64, interp: &mut Interpreter) {
        let dir = if x < self.knob_x { -1.0 } else { 1.0 };
        let step = if self.is_discrete {
            dir
        } else {
            dir * ((self.slider_max - self.slider_min) / 100.0)
        };
        let cur = string_to_number(&self.readout.contents);
        self.set_slider_value(cur + step, interp);
    }

    pub fn set_slider_value(&mut self, value: f64, interp: &mut Interpreter) {
        let mut v = if self.is_discrete {
            as3_round(value)
        } else {
            as3_round(value * 100.0) / 100.0
        };
        v = v.max(self.slider_min).min(self.slider_max);
        if let Some(tn) = self.target_name.clone() {
            if let Some(target) = interp.obj_named(&tn) {
                let param = self.param_str().to_string();
                interp.set_var(&target, &param, Value::Number(v));
            }
        }
        self.show_value(&Value::Number(v));
    }

    /// 对应 `writeJSON`。
    pub fn write_json(&self) -> Json {
        let mut o = Json::object();
        o.set(
            "target",
            self.target_name
                .clone()
                .map(Json::String)
                .unwrap_or(Json::Null),
        );
        o.set("cmd", Json::String(self.cmd.clone()));
        o.set(
            "param",
            self.param.clone().map(Json::String).unwrap_or(Json::Null),
        );
        o.set("color", Json::Number(self.readout.get_color() as f64));
        o.set("label", Json::String(self.label.clone()));
        o.set("mode", Json::Number(self.mode as f64));
        o.set("sliderMin", Json::Number(self.slider_min));
        o.set("sliderMax", Json::Number(self.slider_max));
        o.set("isDiscrete", Json::Bool(self.is_discrete));
        o.set("x", Json::Number(self.x));
        o.set("y", Json::Number(self.y));
        o.set("visible", Json::Bool(self.visible));
        o
    }

    /// 对应 `readJSON`：`target_is_stage` 用于 `getVar:` 的默认标签与颜色。
    pub fn read_json(j: &Json, target_is_stage: bool) -> Self {
        let target_name = j.get_str("target");
        let cmd = j.get_str("cmd").unwrap_or_default();
        let param = j.get_str("param");
        let mut w = Watcher::new();
        if cmd == "getVar:" {
            let p = param.clone().unwrap_or_default();
            let tn = target_name.clone().unwrap_or_default();
            w.init_for_var(&tn, &p, target_is_stage);
        } else {
            let color = j
                .get_f64("color")
                .map(|n| n as i64 as i32)
                .unwrap_or(specs::VARIABLE_COLOR);
            let label = j.get_str("label").unwrap_or_default();
            w.init_watcher(target_name, &cmd, param, color, &label);
        }
        w.slider_min = j.get_f64("sliderMin").unwrap_or(0.0);
        w.slider_max = j.get_f64("sliderMax").unwrap_or(100.0);
        w.is_discrete = j.get_bool("isDiscrete").unwrap_or(true);
        w.set_mode(j.get_f64("mode").map(|n| n as i32).unwrap_or(1));
        w.x = j.get_f64("x").unwrap_or(0.0);
        w.y = j.get_f64("y").unwrap_or(0.0);
        w.visible = j.get_bool("visible").unwrap_or(true);
        w
    }
}

fn as3_int_to_f64(v: f64) -> f64 {
    // AS3 `int(v)` 对大数按 32 位截断；NaN/Infinity -> 0。
    if !v.is_finite() {
        return 0.0;
    }
    (v as i64 as i32) as f64
}

fn make_video_motion_block(parts: &[&str]) -> BlockRef {
    let mut b = Block::new("video %s on %s", "r", 0, "senseVideoMotion");
    b.args = parts
        .iter()
        .map(|s| Arg::Literal(BlockArg::new('s', Value::String((*s).to_string()), "")))
        .collect();
    Rc::new(RefCell::new(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watcher_initial_layout_and_modes() {
        let mut w = Watcher::new();
        // 构造器只建立子对象，不做 fixLayout（frame 保持 WatcherFrame 默认 80x60）。
        assert_eq!((w.frame.w, w.frame.h), (80, 60));
        w.set_mode(NORMAL_MODE);
        assert_eq!(w.frame.w, 5 + 40 + 15);
        assert_eq!(w.frame.h, 21);
        assert_eq!(w.readout_x, 13);
        assert!(!w.slider_visible && !w.knob_visible);
        w.set_mode(LARGE_MODE);
        assert_eq!(w.frame.h, 31);
        assert!(!w.label_visible && !w.frame_visible);
        assert_eq!(w.readout_x, 0);
        w.set_mode(NORMAL_MODE);
        assert!(w.label_visible && w.frame_visible);
    }

    #[test]
    fn watcher_slider_min_max_discrete_rule() {
        let mut w = Watcher::new();
        w.set_slider_min_max(0.0, 100.0, 24.0);
        assert!(w.is_discrete);
        w.set_slider_min_max(0.0, 100.0, 2.7);
        assert!(!w.is_discrete);
        w.set_slider_min_max(-45.0, 45.0, 0.0);
        assert!(w.is_discrete);
    }

    #[test]
    fn watcher_json_roundtrip_var_watcher() {
        let mut w = Watcher::new();
        w.init_for_var("Stage", "score", true);
        w.set_mode(SLIDER_MODE);
        w.slider_min = 1.0;
        w.slider_max = 10.0;
        w.is_discrete = true;
        w.x = 12.0;
        w.y = 34.0;
        let j = w.write_json();
        assert_eq!(j.get_str("target"), Some("Stage".to_string()));
        assert_eq!(j.get_str("label"), Some("score".to_string()));
        assert_eq!(j.get_f64("mode"), Some(3.0));
        let w2 = Watcher::read_json(&j, true);
        assert_eq!(w2.cmd, "getVar:");
        assert_eq!(w2.param.as_deref(), Some("score"));
        assert_eq!(w2.mode, SLIDER_MODE);
        assert_eq!(w2.slider_max, 10.0);
        assert!(w2.is_discrete);
        assert_eq!((w2.x, w2.y), (12.0, 34.0));
    }

    #[test]
    fn watcher_get_value_variable_and_sprite_fields() {
        let mut interp = Interpreter::new();
        let mut w = Watcher::new();
        w.init_for_var("Stage", "score", true);
        w.get_value(&mut interp); // creates missing variable path via lookup only -> none
        let stage = interp.stage.clone();
        interp.set_var(&stage, "score", Value::Number(42.0));
        assert_eq!(w.get_value(&mut interp), Value::Number(42.0));
        let spr = crate::scratch::obj::ScratchObj::new_sprite("Cat");
        interp.obj_list.push(spr.clone());
        interp.set_var(&spr, "x", Value::Number(1.0));
        let mut sw = Watcher::new();
        sw.init_watcher(Some("Cat".into()), "xpos", None, 1, "x");
        let v = sw.get_value(&mut interp);
        assert!(matches!(v, Value::Number(_)));
        let mut tw = Watcher::new();
        tw.init_watcher(Some("Stage".into()), "timer", None, 1, "timer");
        assert_eq!(tw.get_value(&mut interp), Value::Number(0.0));
        let mut uw = Watcher::new();
        uw.init_watcher(Some("Stage".into()), "nope", None, 1, "n");
        assert_eq!(uw.get_value(&mut interp), Value::String("unknown: nope".into()));
    }
}
