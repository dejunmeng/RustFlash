//! `primitives/LooksPrims.as` 的 Rust 移植。

use crate::blocks::BlockRef;
use crate::interpreter::Interpreter;
use crate::value::Value;

pub fn dispatch_looks(interp: &mut Interpreter, op: &str, block: &BlockRef) -> Value {
    match op {
        "lookLike:" | "showBackground:" => {
            interp.prim_show_costume(block);
            Value::Null
        }
        "nextCostume" | "nextBackground" => {
            interp.prim_next_costume();
            Value::Null
        }
        "costumeIndex" => {
            let v = interp
                .target_obj()
                .map(|o| o.borrow().costume_number() as f64)
                .unwrap_or(1.0);
            Value::Number(v)
        }
        "costumeName" => Value::String(
            interp
                .target_obj()
                .and_then(|o| {
                    let ob = o.borrow();
                    ob.current_costume().map(|c| c.costume_name.clone())
                })
                .unwrap_or_default(),
        ),
        "backgroundIndex" => Value::Number(interp.stage.borrow().costume_number() as f64),
        "sceneName" => Value::String(interp.scene_name()),
        "switchScene" => {
            let is_stage = interp
                .target_obj()
                .map(|o| o.borrow().is_stage)
                .unwrap_or(false);
            if is_stage {
                let v = interp.arg(block, 0).to_string_value();
                interp.start_scene_by_name(&v, false);
            }
            Value::Null
        }
        "nextScene" => {
            interp.start_scene_by_name("next scene", false);
            Value::Null
        }
        "startScene" => {
            let v = interp.arg(block, 0).to_string_value();
            interp.start_scene_by_name(&v, false);
            Value::Null
        }
        "startSceneAndWait" => {
            let v = interp.arg(block, 0).to_string_value();
            interp.start_scene_by_name(&v, true);
            Value::Null
        }
        "say:" => {
            interp.prim_show_bubble(block, "talk");
            Value::Null
        }
        "think:" => {
            interp.prim_show_bubble(block, "think");
            Value::Null
        }
        "say:duration:elapsed:from:" => {
            interp.prim_show_bubble_and_wait(block, "talk");
            Value::Null
        }
        "think:duration:elapsed:from:" => {
            interp.prim_show_bubble_and_wait(block, "think");
            Value::Null
        }
        "changeGraphicEffect:by:" => {
            if let Some(o) = interp.target_obj() {
                let effect = interp.arg(block, 0).to_string_value();
                let delta = interp.numarg(block, 1);
                let mut ob = o.borrow_mut();
                let cur = ob.filters.get(&effect);
                ob.filters.set(&effect, cur + delta);
                let visible = ob.visible;
                drop(ob);
                if visible {
                    interp.redraw();
                }
            }
            Value::Null
        }
        "setGraphicEffect:to:" => {
            if let Some(o) = interp.target_obj() {
                let effect = interp.arg(block, 0).to_string_value();
                let val = interp.numarg(block, 1);
                let mut ob = o.borrow_mut();
                ob.filters.set(&effect, val);
                let visible = ob.visible;
                drop(ob);
                if visible {
                    interp.redraw();
                }
            }
            Value::Null
        }
        "filterReset" => {
            if let Some(o) = interp.target_obj() {
                o.borrow_mut().filters.reset_all();
                let visible = o.borrow().visible;
                if visible {
                    interp.redraw();
                }
            }
            Value::Null
        }
        "changeSizeBy:" => {
            if let Some(t) = interp.target_sprite() {
                let old_scale = t
                    .borrow()
                    .sprite
                    .as_ref()
                    .map(|s| s.scale_x)
                    .unwrap_or(1.0);
                let delta = interp.numarg(block, 0);
                let size = t
                    .borrow()
                    .sprite
                    .as_ref()
                    .map(|s| s.get_size())
                    .unwrap_or(100.0);
                set_sprite_size(&t, size + delta);
                let new_scale = t
                    .borrow()
                    .sprite
                    .as_ref()
                    .map(|s| s.scale_x)
                    .unwrap_or(1.0);
                let visible = t.borrow().visible;
                if visible && new_scale != old_scale {
                    interp.redraw();
                }
            }
            Value::Null
        }
        "setSizeTo:" => {
            if let Some(t) = interp.target_sprite() {
                let percent = interp.numarg(block, 0);
                set_sprite_size(&t, percent);
                let visible = t.borrow().visible;
                if visible {
                    interp.redraw();
                }
            }
            Value::Null
        }
        "scale" => Value::Number(
            interp
                .target_sprite()
                .and_then(|t| t.borrow().sprite.as_ref().map(|s| s.get_size()))
                .unwrap_or(100.0),
        ),
        "show" => {
            if let Some(t) = interp.target_sprite() {
                t.borrow_mut().visible = true;
                interp.redraw();
            }
            Value::Null
        }
        "hide" => {
            if let Some(t) = interp.target_sprite() {
                t.borrow_mut().visible = false;
                // 原版：隐藏后检查 `if (_loc2.visible)` 才 redraw，此时为 false，不触发。
                let visible = t.borrow().visible;
                if visible {
                    interp.redraw();
                }
            }
            Value::Null
        }
        "hideAll" => {
            let is_stage = interp
                .target_obj()
                .map(|o| o.borrow().is_stage)
                .unwrap_or(false);
            if !is_stage {
                return Value::Null;
            }
            interp.delete_clones();
            for o in interp.obj_list.clone() {
                let mut ob = o.borrow_mut();
                if ob.is_sprite() {
                    ob.visible = false;
                    if let Some(sp) = ob.sprite.as_mut() {
                        sp.bubble = None;
                    }
                }
            }
            interp.redraw();
            Value::Null
        }
        "comeToFront" => {
            if let Some(t) = interp.target_sprite() {
                if let Some(idx) = interp
                    .obj_list
                    .iter()
                    .position(|o| std::rc::Rc::ptr_eq(o, &t))
                {
                    let item = interp.obj_list.remove(idx);
                    interp.obj_list.push(item);
                }
                let visible = t.borrow().visible;
                if visible {
                    interp.redraw();
                }
            }
            Value::Null
        }
        "goBackByLayers:" => {
            if let Some(t) = interp.target_sprite() {
                if let Some(idx) = interp
                    .obj_list
                    .iter()
                    .position(|o| std::rc::Rc::ptr_eq(o, &t))
                {
                    let n = interp.numarg(block, 0);
                    let mut new_idx = idx as f64 - n;
                    new_idx = new_idx.max(0.0).min((interp.obj_list.len() - 1) as f64);
                    let new_idx = new_idx.trunc() as usize;
                    if new_idx != idx {
                        let item = interp.obj_list.remove(idx);
                        interp.obj_list.insert(new_idx.min(interp.obj_list.len()), item);
                    }
                }
                let visible = t.borrow().visible;
                if visible {
                    interp.redraw();
                }
            }
            Value::Null
        }
        "setVideoState" => {
            let is_stage = interp
                .target_obj()
                .map(|o| o.borrow().is_stage)
                .unwrap_or(false);
            if is_stage {
                let state = interp.arg(block, 0).to_string_value();
                interp.set_video_state(&state);
            }
            Value::Null
        }
        "setVideoTransparency" => {
            let is_stage = interp
                .target_obj()
                .map(|o| o.borrow().is_stage)
                .unwrap_or(false);
            if is_stage {
                let percent = interp.arg(block, 0).to_number();
                interp.set_video_transparency(percent);
            }
            Value::Null
        }
        "scrollAlign" => {
            let is_stage = interp
                .target_obj()
                .map(|o| o.borrow().is_stage)
                .unwrap_or(false);
            if is_stage {
                let align = interp.arg(block, 0).to_string_value();
                interp.scroll_align(&align);
            }
            Value::Null
        }
        "scrollRight" => {
            let is_stage = interp
                .target_obj()
                .map(|o| o.borrow().is_stage)
                .unwrap_or(false);
            if is_stage {
                let dx = interp.numarg(block, 0);
                interp.scroll_right(dx);
            }
            Value::Null
        }
        "scrollUp" => {
            let is_stage = interp
                .target_obj()
                .map(|o| o.borrow().is_stage)
                .unwrap_or(false);
            if is_stage {
                let dy = interp.numarg(block, 0);
                interp.scroll_up(dy);
            }
            Value::Null
        }
        "xScroll" => Value::Number(
            interp
                .stage
                .borrow()
                .stage
                .as_ref()
                .map(|s| s.x_scroll)
                .unwrap_or(0.0),
        ),
        "yScroll" => Value::Number(
            interp
                .stage
                .borrow()
                .stage
                .as_ref()
                .map(|s| s.y_scroll)
                .unwrap_or(0.0),
        ),
        _ => Value::Null,
    }
}

fn set_sprite_size(t: &crate::scratch::ObjRef, percent: f64) {
    let mut ob = t.borrow_mut();
    // 与原版 ScratchSprite.setSize 同规则：限制在 5px 最小与 1.5 倍舞台内。
    let (w, h) = match ob.current_costume() {
        Some(c) => (c.width(), c.height()),
        None => return,
    };
    let w = w.max(1.0);
    let h = h.max(1.0);
    let scale = percent / 100.0;
    let min_scale = 1.0f64.min((5.0 / w).max(5.0 / h));
    let max_scale = (1.5 * 480.0 / w).min(1.5 * 360.0 / h);
    let scale = scale.max(min_scale).min(max_scale);
    if let Some(sp) = ob.sprite.as_mut() {
        sp.scale_y = scale;
        sp.scale_x = scale;
    }
}

impl Interpreter {
    pub fn prim_show_costume(&mut self, block: &BlockRef) {
        let Some(o) = self.target_obj() else {
            return;
        };
        let arg = self.arg(block, 0);
        let mut ob = o.borrow_mut();
        match &arg {
            Value::Number(n) => ob.show_costume(*n - 1.0),
            _ => {
                let s = arg.to_string_value();
                let idx = ob.index_of_costume_named(&s);
                if idx >= 0 {
                    ob.show_costume(idx as f64);
                } else if s == "previous costume" {
                    let cur = ob.current_costume_index;
                    ob.show_costume(cur - 1.0);
                } else if s == "next costume" {
                    let cur = ob.current_costume_index;
                    ob.show_costume(cur + 1.0);
                } else {
                    let n = crate::value::string_to_number(&s);
                    if !n.is_nan() {
                        ob.show_costume(n - 1.0);
                    } else {
                        return;
                    }
                }
            }
        }
        let visible = ob.visible;
        drop(ob);
        if visible {
            self.redraw();
        }
    }

    pub fn prim_next_costume(&mut self) {
        let Some(o) = self.target_obj() else {
            return;
        };
        let mut ob = o.borrow_mut();
        let next = ob.current_costume_index + 1.0;
        ob.show_costume(next);
        let visible = ob.visible;
        drop(ob);
        if visible {
            self.redraw();
        }
    }

    pub fn prim_show_bubble(&mut self, block: &BlockRef, kind: &str) {
        let Some(t) = self.target_sprite() else {
            return;
        };
        let text = self.arg(block, 0);
        let text = if matches!(text, Value::Null) {
            "NULL".to_string()
        } else {
            text.to_string_value()
        };
        t.borrow_mut().show_bubble(&text, kind, false);
        let visible = t.borrow().visible;
        if visible {
            self.redraw();
        }
    }

    pub fn prim_show_bubble_and_wait(&mut self, block: &BlockRef, kind: &str) {
        let Some(t) = self.target_sprite() else {
            return;
        };
        let first_time = self
            .active_thread()
            .map(|th| th.first_time)
            .unwrap_or(false);
        if first_time {
            let text = self.arg(block, 0).to_string_value();
            let dur = self.numarg(block, 1);
            t.borrow_mut().show_bubble(&text, kind, false);
            let visible = t.borrow().visible;
            if visible {
                self.redraw();
            }
            self.start_timer(dur);
        } else if self.check_timer() {
            t.borrow_mut().hide_bubble();
        }
    }

    pub fn start_scene_by_name(&mut self, name: &str, wait_flag: bool) {
        let mut scene_name = name.to_string();
        if name == "next scene" {
            let idx = self.stage.borrow().current_costume_index as i32 + 1;
            scene_name = self.scene_name_at(idx);
        } else if name == "previous scene" {
            let idx = self.stage.borrow().current_costume_index as i32 - 1;
            scene_name = self.scene_name_at(idx);
        }
        self.start_scene(&scene_name, wait_flag);
    }

    #[allow(dead_code)]
    pub fn scene_name_at(&self, idx: i32) -> String {
        let stage = self.stage.borrow();
        let len = stage.costumes.len() as i32;
        if len == 0 {
            return String::new();
        }
        let pos = ((idx + len) % len) as usize;
        stage
            .costumes
            .get(pos)
            .map(|c| c.costume_name.clone())
            .unwrap_or_default()
    }
}
