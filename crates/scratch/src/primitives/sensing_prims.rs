//! `primitives/SensingPrims.as` 的 Rust 移植。

use crate::blocks::BlockRef;
use crate::interpreter::Interpreter;
use crate::render;
use crate::scratch::obj::ScratchObj;
use crate::value::Value;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn dispatch_sensing(interp: &mut Interpreter, op: &str, block: &BlockRef) -> Value {
    match op {
        "touching:" => Value::Bool(interp.prim_touching(block)),
        "touchingColor:" => Value::Bool(interp.prim_touching_color(block, false)),
        "color:sees:" => Value::Bool(interp.prim_touching_color(block, true)),
        "doAsk" => {
            interp.prim_ask(block);
            Value::Null
        }
        "answer" => Value::String(interp.last_answer.clone()),
        "mousePressed" => Value::Bool(interp.mouse_down),
        "mouseX" => Value::Number(interp.scratch_mouse_x() as f64),
        "mouseY" => Value::Number(interp.scratch_mouse_y() as f64),
        "timer" => Value::Number(interp.timer()),
        "timerReset" => {
            interp.timer_reset();
            Value::Null
        }
        "keyPressed:" => {
            let name = interp.arg(block, 0).to_string_value();
            Value::Bool(interp.is_key_down_by_name(&name))
        }
        "distanceTo:" => {
            let arg = interp.arg(block, 0);
            let Some(target) = interp.target_sprite() else {
                return Value::Number(0.0);
            };
            let Some((tx, ty)) = interp.mouse_or_sprite_position(&arg) else {
                return Value::Number(0.0);
            };
            let (x, y) = target
                .borrow()
                .sprite
                .as_ref()
                .map(|s| (s.scratch_x, s.scratch_y))
                .unwrap_or((0.0, 0.0));
            let dx = tx - x;
            let dy = ty - y;
            Value::Number((dx * dx + dy * dy).sqrt())
        }
        "getAttribute:of:" => interp.prim_get_attribute(block),
        "getUserId" => Value::String(interp.user_uid.clone()),
        "soundLevel" => Value::Number(interp.sound_level() as f64),
        "isLoud" => Value::Bool(interp.is_loud()),
        "timestamp" => Value::Number(prim_timestamp()),
        "timeAndDate" => {
            let kind = interp.arg(block, 0).to_string_value();
            interp.get_time_string(&kind)
        }
        "sensor:" => {
            let name = interp.arg(block, 0).to_string_value();
            Value::Number(interp.get_sensor(&name))
        }
        "sensorPressed:" => {
            let name = interp.arg(block, 0).to_string_value();
            Value::Bool(interp.get_boolean_sensor(&name))
        }
        "showVariable:" => {
            interp.prim_show_or_hide_variable(block, true);
            Value::Null
        }
        "hideVariable:" => {
            interp.prim_show_or_hide_variable(block, false);
            Value::Null
        }
        _ => Value::Null,
    }
}

fn prim_timestamp() -> f64 {
    // Scratch: (Date.now() - Date(2000,0,1)) 本地时间差 / 一天毫秒数。
    // 这里使用 UTC 近似（无 chrono/tz 依赖）。
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0);
    let jan_2000_ms = 946_684_800_000.0f64;
    (now_ms - jan_2000_ms) / 86_400_000.0
}

impl Interpreter {
    fn prim_touching(&mut self, block: &BlockRef) -> bool {
        let Some(target) = self.target_sprite() else {
            return false;
        };
        let arg = self.arg(block, 0);
        let name = arg.to_string_value();
        if name == "_edge_" {
            let bounds = target.borrow().sprite_bounds();
            return bounds.x < 0.0
                || bounds.right() > 480.0
                || bounds.y < 0.0
                || bounds.bottom() > 360.0;
        }
        if name == "_mouse_" {
            return self.mouse_touches(&target);
        }
        if !target.borrow().visible {
            return false;
        }
        for other in self.sprites_and_clones_named(&name) {
            if !other.borrow().visible {
                continue;
            }
            let a = target.borrow();
            let b = other.borrow();
            if render::sprites_touching(&a, &b) {
                return true;
            }
        }
        false
    }

    pub fn mouse_touches(&self, target: &crate::scratch::ObjRef) -> bool {
        let sx = 240.0 + self.mouse_x;
        let sy = 180.0 - self.mouse_y;
        let ob = target.borrow();
        let bounds = ob.sprite_bounds();
        if !bounds.contains(sx, sy) {
            return false;
        }
        render::sprite_pixel_at(&ob, sx, sy).is_some()
    }

    fn color_arg(&mut self, block: &BlockRef, index: usize) -> u32 {
        let v = self.arg(block, index).to_number();
        let n = if v.is_nan() { 0 } else { v as i64 };
        0xFF00_0000 | ((n & 0xFF_FFFF) as u32)
    }

    /// `touchingColor:`（`color_sees == false`）与 `color:sees:`（true）。
    fn prim_touching_color(&mut self, block: &BlockRef, color_sees: bool) -> bool {
        let Some(target) = self.target_sprite() else {
            return false;
        };
        let (target_color, stage_color) = if color_sees {
            (Some(self.color_arg(block, 0)), self.color_arg(block, 1))
        } else {
            (None, self.color_arg(block, 0))
        };
        let cache_key = (
            std::rc::Rc::as_ptr(&target) as *const () as usize,
            target_color,
            stage_color,
        );
        if let Some(&(_, _, _, hit)) = self
            .touching_color_cache
            .iter()
            .find(|entry| (entry.0, entry.1, entry.2) == cache_key)
        {
            return hit;
        }
        // 只渲染目标精灵包围盒覆盖的 ROI（不含目标本身），而不是整幅 480×360 舞台。
        let bounds = target.borrow().sprite_bounds();
        let x0 = (bounds.x.floor() as i32).max(0);
        let y0 = (bounds.y.floor() as i32).max(0);
        let x1 = (bounds.right().ceil() as i32).min(480);
        let y1 = (bounds.bottom().ceil() as i32).min(360);
        if x0 >= x1 || y0 >= y1 {
            return false;
        }
        let stage_bmp = render::render_stage_region_excluding(
            self,
            Some(&target),
            x0,
            y0,
            x1,
            y1,
        );
        let ob = target.borrow();
        let hit = render::sprite_touches_stage_region(
            &ob,
            &stage_bmp,
            x0,
            y0,
            target_color,
            stage_color,
        );
        drop(ob);
        self.touching_color_cache.push((
            cache_key.0,
            cache_key.1,
            cache_key.2,
            hit,
        ));
        hit
    }

    fn prim_ask(&mut self, block: &BlockRef) {
        if self.ask_prompt_showing() {
            self.do_yield();
            return;
        }
        let Some(target) = self.target_obj() else {
            return;
        };
        let first_time = self
            .active_thread()
            .map(|t| t.first_time)
            .unwrap_or(false);
        if first_time {
            let text = self.arg(block, 0).to_string_value();
            let is_visible_sprite = {
                let ob = target.borrow();
                ob.is_sprite() && ob.visible
            };
            if is_visible_sprite {
                target.borrow_mut().show_bubble(&text, "talk", true);
                self.show_ask_prompt("");
            } else {
                self.show_ask_prompt(&text);
            }
            if let Some(t) = self.active_thread_mut() {
                t.first_time = false;
            }
            self.do_yield();
        } else {
            let is_visible_sprite = {
                let ob = target.borrow();
                ob.is_sprite() && ob.visible
            };
            if is_visible_sprite {
                target.borrow_mut().hide_bubble();
            }
            if let Some(t) = self.active_thread_mut() {
                t.first_time = true;
            }
        }
    }

    fn prim_get_attribute(&mut self, block: &BlockRef) -> Value {
        let attr = self.arg(block, 0);
        let attr_s = attr.to_string_value();
        let obj_name = self.arg(block, 1).to_string_value();
        let Some(obj) = self.obj_named(&obj_name) else {
            return Value::Number(0.0);
        };
        let ob = obj.borrow();
        if ob.is_sprite() {
            let sp = ob.sprite.as_ref().unwrap();
            match attr_s.as_str() {
                "x position" => return Value::Number(sp.scratch_x),
                "y position" => return Value::Number(sp.scratch_y),
                "direction" => return Value::Number(sp.direction),
                "costume #" => return Value::Number(ob.costume_number() as f64),
                "costume name" => {
                    return Value::String(
                        ob.current_costume()
                            .map(|c| c.costume_name.clone())
                            .unwrap_or_default(),
                    )
                }
                "size" => return Value::Number(sp.get_size()),
                "volume" => return Value::Number(ob.volume),
                _ => {}
            }
        }
        if ob.is_stage {
            match attr_s.as_str() {
                "background #" | "scene #" => return Value::Number(ob.costume_number() as f64),
                "scene name" => {
                    return Value::String(
                        ob.current_costume()
                            .map(|c| c.costume_name.clone())
                            .unwrap_or_default(),
                    )
                }
                "volume" => return Value::Number(ob.volume),
                _ => {}
            }
        }
        if ob.owns_var(&attr_s) {
            if let Some(v) = ob.own_var(&attr_s) {
                return v.value.clone();
            }
        }
        Value::Number(0.0)
    }

    fn prim_show_or_hide_variable(&mut self, block: &BlockRef, show: bool) {
        let Some(target) = self.target_obj() else {
            return;
        };
        let name = self.arg(block, 0).to_string_value();
        let owner = self.lookup_var_owner(&target, &name);
        if let Some(owner) = owner {
            if let Some(v) = owner.borrow_mut().own_var_mut(&name) {
                v.watcher = if show { Some(1) } else { None };
            }
            return;
        }
        if let Some(list) = self.lookup_list(&target, &name) {
            list.borrow_mut().visible = show;
        }
    }
}

/// 便于测试/宿主调用的辅助：对象内是否存在某变量。
pub fn owns_var(obj: &ScratchObj, name: &str) -> bool {
    obj.owns_var(name)
}
