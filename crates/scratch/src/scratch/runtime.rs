//! `ScratchRuntime.as` 的 Rust 移植。
//!
//! 原版 `ScratchRuntime` 与 `Interpreter` 通过全局 `Scratch.app` 互相引用；
//! 这里将运行期字段合入 [`Interpreter`]，并在本模块以第二个 `impl` 块实现
//! 运行时方法（绿旗、广播、键盘、计时器、提问、克隆、传感器等）。

use crate::blocks::{walk_blocks, Arg, BlockIO, BlockRef};
use crate::interpreter::Interpreter;
use crate::json::Json;
use crate::scratch::obj::{FilterPack, ListRef, ScratchObj};
use crate::scratch::{costume::ScratchCostume, ObjRef};
use crate::utils::Color;
use crate::value::Value;
use std::rc::Rc;

impl Interpreter {
    // ---------- 对象/脚本遍历 ----------

    /// 对应 `stagePane.allObjects()`：所有非克隆/克隆精灵 + 舞台。
    pub fn all_objects(&self) -> Vec<ObjRef> {
        let mut v = self.obj_list.clone();
        v.push(self.stage.clone());
        v
    }

    pub fn sprites(&self) -> Vec<ObjRef> {
        self.obj_list
            .iter()
            .filter(|o| !o.borrow().is_clone)
            .cloned()
            .collect()
    }

    pub fn obj_named(&self, name: &str) -> Option<ObjRef> {
        if name == "Stage" || name == self.stage.borrow().obj_name {
            return Some(self.stage.clone());
        }
        // `ScratchStage.objNamed` 只经 `spriteNamed` 查找非克隆精灵。
        self.obj_list
            .iter()
            .find(|o| !o.borrow().is_clone && o.borrow().obj_name == name)
            .cloned()
    }

    pub fn sprite_named(&self, name: &str) -> Option<ObjRef> {
        self.obj_list
            .iter()
            .find(|o| !o.borrow().is_clone && o.borrow().obj_name == name)
            .cloned()
    }

    pub fn sprites_and_clones_named(&self, name: &str) -> Vec<ObjRef> {
        self.obj_list
            .iter()
            .filter(|o| o.borrow().obj_name == name)
            .cloned()
            .collect()
    }

    /// 原版 `allStacksAndOwnersDo`：倒序遍历精灵（含克隆）的脚本，再遍历舞台脚本。
    pub fn all_stacks_and_owners(&self) -> Vec<(BlockRef, ObjRef)> {
        let mut out = Vec::new();
        for obj in self.obj_list.iter().rev() {
            let scripts = obj.borrow().scripts.clone();
            for s in scripts {
                out.push((s, obj.clone()));
            }
        }
        let stage_scripts = self.stage.borrow().scripts.clone();
        for s in stage_scripts {
            out.push((s, self.stage.clone()));
        }
        out
    }

    pub fn all_stacks(&self) -> Vec<BlockRef> {
        self.all_stacks_and_owners()
            .into_iter()
            .map(|(b, _)| b)
            .collect()
    }

    pub fn all_stacks_and_owners_do(&self, mut f: impl FnMut(&BlockRef, &ObjRef)) {
        for (b, o) in self.all_stacks_and_owners() {
            f(&b, &o);
        }
    }

    // ---------- 变量与列表 ----------

    pub fn lookup_var_owner(&self, target: &ObjRef, name: &str) -> Option<ObjRef> {
        if target.borrow().owns_var(name) {
            return Some(target.clone());
        }
        if !Rc::ptr_eq(target, &self.stage) && self.stage.borrow().owns_var(name) {
            return Some(self.stage.clone());
        }
        None
    }

    pub fn lookup_var(&self, target: &ObjRef, name: &str) -> Option<Value> {
        let owner = self.lookup_var_owner(target, name)?;
        let v = owner.borrow().own_var(name).map(|v| v.value.clone());
        v
    }

    pub fn var_exists(&self, target: &ObjRef, name: &str) -> bool {
        self.lookup_var_owner(target, name).is_some()
    }

    /// 返回 `(owner, name)`；若不存在，按原版在 `target` 上新建。
    pub fn lookup_or_create_var_ref(&self, target: &ObjRef, name: &str) -> (ObjRef, String) {
        if let Some(owner) = self.lookup_var_owner(target, name) {
            return (owner, name.to_string());
        }
        target.borrow_mut().lookup_or_create_own_var(name);
        (target.clone(), name.to_string())
    }

    pub fn get_var(&mut self, target: &ObjRef, name: &str) -> Value {
        let (owner, n) = self.lookup_or_create_var_ref(target, name);
        let v = owner
            .borrow()
            .own_var(&n)
            .map(|v| v.value.clone())
            .unwrap_or(Value::Number(0.0));
        v
    }

    pub fn set_var(&mut self, target: &ObjRef, name: &str, value: Value) {
        let (owner, n) = self.lookup_or_create_var_ref(target, name);
        let persistent = {
            let mut o = owner.borrow_mut();
            let var = o.lookup_or_create_own_var(&n);
            var.value = value.clone();
            var.is_persistent
        };
        if persistent {
            self.update_persistent_var(&n, value);
        }
    }

    pub fn change_var(&mut self, target: &ObjRef, name: &str, delta: f64) -> Value {
        let (owner, n) = self.lookup_or_create_var_ref(target, name);
        let (new_val, persistent) = {
            let mut o = owner.borrow_mut();
            let var = o.lookup_or_create_own_var(&n);
            let cur = var.value.to_number();
            let nv = cur + delta;
            var.value = Value::Number(nv);
            (var.value.clone(), var.is_persistent)
        };
        if persistent {
            self.update_persistent_var(&n, new_val.clone());
        }
        new_val
    }

    fn update_persistent_var(&mut self, name: &str, value: Value) {
        if let Some((_, v)) = self.persistent_vars.iter_mut().find(|(n, _)| n == name) {
            *v = value;
        } else {
            self.persistent_vars.push((name.to_string(), value));
        }
    }

    pub fn lookup_list_owner(&self, target: &ObjRef, name: &str) -> Option<ObjRef> {
        if target.borrow().owns_list(name) {
            return Some(target.clone());
        }
        if !Rc::ptr_eq(target, &self.stage) && self.stage.borrow().owns_list(name) {
            return Some(self.stage.clone());
        }
        None
    }

    pub fn lookup_list(&self, target: &ObjRef, name: &str) -> Option<ListRef> {
        let owner = self.lookup_list_owner(target, name)?;
        let l = owner.borrow().own_list(name);
        l
    }

    pub fn lookup_or_create_list(&self, target: &ObjRef, name: &str) -> ListRef {
        if let Some(l) = self.lookup_list(target, name) {
            return l;
        }
        target.borrow_mut().lookup_or_create_own_list(name)
    }

    pub fn delete_var_from(&mut self, target: &ObjRef, name: &str) {
        let mut o = target.borrow_mut();
        let removed: Vec<_> = o
            .variables
            .iter()
            .filter(|v| v.name == name)
            .map(|v| v.name.clone())
            .collect();
        o.variables.retain(|v| v.name != name);
        for _ in removed {
            // 原版 watcher 从父容器移除；这里仅清除引用。
        }
    }

    pub fn delete_list_from(&mut self, target: &ObjRef, name: &str) {
        target.borrow_mut().lists.retain(|l| l.borrow().list_name != name);
    }

    pub fn rename_variable_in(&mut self, target: &ObjRef, old: &str, new: &str) {
        let owner = self.lookup_var_owner(target, old);
        if let Some(owner) = owner {
            if let Some(v) = owner.borrow_mut().own_var_mut(old) {
                v.name = new.to_string();
            }
        } else {
            target.borrow_mut().lookup_or_create_own_var(new);
        }
        self.update_var_refs(old, new);
    }

    pub fn update_var_refs(&mut self, old: &str, new: &str) {
        for b in self.all_uses_of_variable(old) {
            let get_var = b.borrow().op == crate::specs::GET_VAR;
            if get_var {
                b.borrow_mut().set_spec(new);
            } else if let Some(Arg::Literal(a)) = b.borrow_mut().args.get_mut(0) {
                a.set_arg_value(Value::String(new.to_string()));
            }
        }
    }

    pub fn all_uses_of_variable(&self, name: &str) -> Vec<BlockRef> {
        let mut result = Vec::new();
        for stack in self.all_stacks() {
            walk_blocks(&stack, &mut |b| {
                let bb = b.borrow();
                if bb.op == crate::specs::GET_VAR && bb.spec == name {
                    drop(bb);
                    result.push(b.clone());
                    return;
                }
                if (bb.op == crate::specs::SET_VAR || bb.op == crate::specs::CHANGE_VAR)
                    && bb
                        .args
                        .first()
                        .and_then(|a| a.literal_value())
                        .map(|v| v.to_string_value() == name)
                        .unwrap_or(false)
                {
                    drop(bb);
                    result.push(b.clone());
                }
            });
        }
        result
    }

    pub fn all_calls_of(&self, spec: &str) -> Vec<BlockRef> {
        let mut result = Vec::new();
        for stack in self.all_stacks() {
            walk_blocks(&stack, &mut |b| {
                let bb = b.borrow();
                if bb.op == crate::specs::CALL && bb.spec == spec {
                    drop(bb);
                    result.push(b.clone());
                }
            });
        }
        result
    }

    pub fn update_calls(&mut self) {
        self.clear_all_caches();
    }

    pub fn clear_all_caches(&mut self) {
        for o in self.all_objects() {
            o.borrow_mut().clear_caches();
        }
    }

    // ---------- 运行时生命周期 ----------

    pub fn step_runtime(&mut self) {
        // 每帧开始清空颜色碰撞缓存；帧内解释器循环在无视觉改动时可复用结果。
        self.touching_color_cache.clear();
        // 原版 ScratchRuntime.stepRuntime：先 step 可见 Watcher，再 stepThreads。
        self.step_watchers();
        self.step_threads();
    }

    /// 对应 ScratchRuntime.stepRuntime 中遍历 stagePane.children 的 Watcher.step。
    pub fn step_watchers(&mut self) {
        let count = self.watchers.len();
        for i in 0..count {
            if !self.watchers[i].visible {
                continue;
            }
            let mut w = self.watchers[i].clone();
            w.step(self);
            self.watchers[i] = w;
        }
    }

    /// 对应 `ScratchStage.watchers()`：返回当前生效的 Watcher 列表（克隆快照）。
    pub fn watchers_snapshot(&self) -> Vec<crate::watchers::Watcher> {
        self.watchers.clone()
    }

    /// 对应 `ScratchStage.removeObsoleteWatchers()`：仅保留 target 仍存在的监视器。
    pub fn remove_obsolete_watchers(&mut self) {
        let existing: Vec<String> = self
            .all_objects()
            .iter()
            .map(|o| o.borrow().obj_name.clone())
            .collect();
        let stage_name = self.stage.borrow().obj_name.clone();
        self.watchers.retain(|w| match &w.target_name {
            Some(t) => t == &stage_name || t == "Stage" || existing.iter().any(|n| n == t),
            None => false,
        });
    }

    /// 推进模拟时钟并执行一帧（宿主网页/测试循环调用）。
    pub fn tick(&mut self, delta_ms: f64) {
        self.current_msecs += delta_ms;
        self.step_runtime();
    }

    pub fn start_recording(&mut self) {
        self.clear_recording();
        self.recording = true;
    }

    pub fn stop_recording(&mut self) {
        self.recording = false;
    }

    pub fn clear_recording(&mut self) {
        self.recording = false;
        self.frames.clear();
    }

    pub fn save_frame(&mut self) {
        let frame = crate::render::render_stage_bitmap(self);
        self.frames.push(frame);
    }

    pub fn stop_all(&mut self) {
        self.stop_all_threads();
        for (b, _) in self.all_stacks_and_owners() {
            b.borrow_mut().run_feedback = false;
        }
        // 删除克隆
        let mut removed = Vec::new();
        self.obj_list.retain(|o| {
            if o.borrow().is_clone {
                removed.push(o.clone());
                false
            } else {
                true
            }
        });
        for o in removed {
            self.stop_threads_for(&o, false);
        }
        self.clone_count = 0;
        self.clear_key_down_array();
        self.sound_stop_generation += 1;
        // 清除滤镜与气泡
        self.stage.borrow_mut().filters.reset_all();
        for o in self.all_objects() {
            let mut ob = o.borrow_mut();
            if !ob.is_stage {
                ob.filters.reset_all();
                if let Some(sp) = ob.sprite.as_mut() {
                    sp.bubble = None;
                }
            }
        }
        self.ask_prompt = None;
        // 重置画笔活动层（保留舞台 bitmap，但清空笔迹）
        if let Some(st) = self.stage.borrow_mut().stage.as_mut() {
            st.pen_activity = false;
            st.pen_layer = crate::flash::BitmapData::new(480, 360);
        }
    }

    pub fn start_green_flags(&mut self) {
        self.stop_all();
        for (b, o) in self.all_stacks_and_owners() {
            if b.borrow().op == "whenGreenFlag" {
                self.toggle_thread(&b, o);
            }
        }
    }

    pub fn start_clicked_hats(&mut self, target: &ObjRef) {
        let scripts = target.borrow().scripts.clone();
        for b in scripts {
            if b.borrow().op == "whenClicked" {
                self.restart_thread(&b, target.clone());
            }
        }
    }

    pub fn key_down(&mut self, char_code: i32, key_code: i32) {
        let mut ch = char_code;
        if char_code == 0 {
            ch = self.map_arrow_key(key_code);
        }
        if (65..=90).contains(&ch) {
            ch += 32;
        }
        self.start_key_hats(ch);
        if (0..128).contains(&ch) {
            self.key_is_down[ch as usize] = true;
        }
    }

    pub fn key_up(&mut self, char_code: i32, key_code: i32) {
        let mut ch = char_code;
        if char_code == 0 {
            ch = self.map_arrow_key(key_code);
        }
        if (65..=90).contains(&ch) {
            ch += 32;
        }
        if (0..128).contains(&ch) {
            self.key_is_down[ch as usize] = false;
        }
    }

    pub fn clear_key_down_array(&mut self) {
        for k in self.key_is_down.iter_mut() {
            *k = false;
        }
    }

    pub fn map_arrow_key(&self, key_code: i32) -> i32 {
        match key_code {
            37 => 28,
            38 => 30,
            39 => 29,
            40 => 31,
            _ => 0,
        }
    }

    pub fn start_key_hats(&mut self, ch: i32) {
        let key_name: Option<String> = match ch {
            28 => Some("left arrow".to_string()),
            29 => Some("right arrow".to_string()),
            30 => Some("up arrow".to_string()),
            31 => Some("down arrow".to_string()),
            32 => Some("space".to_string()),
            c if (97..=122).contains(&c) || (48..=57).contains(&c) => {
                char::from_u32(c as u32).map(|c| c.to_string())
            }
            _ => None,
        };
        let key_name = match key_name {
            Some(k) => k,
            None => return,
        };
        for (b, o) in self.all_stacks_and_owners() {
            let bb = b.borrow();
            if bb.op == "whenKeyPressed" {
                let arg0 = bb.args.first().and_then(|a| a.literal_value());
                if arg0.map(|v| v.to_string_value() == key_name).unwrap_or(false) {
                    drop(bb);
                    if !self.is_running(&b, &o) {
                        self.toggle_thread(&b, o);
                    }
                }
            }
        }
    }

    pub fn is_key_down_by_name(&self, name: &str) -> bool {
        // 与 `SensingPrims.primKeyPressed` 一致：仅特殊键名做映射；
        // 普通键取首字符的 UTF-16 码（大写字母查 keyIsDown[65] 为 false，
        // 因为 keyDown 事件会把 A-Z 码转为小写）。
        let code = match name {
            "left arrow" => 28,
            "right arrow" => 29,
            "up arrow" => 30,
            "down arrow" => 31,
            "space" => 32,
            _ => match name.encode_utf16().next() {
                Some(c) => c as i32,
                None => return false,
            },
        };
        if code < 0 || code > 127 {
            return false;
        }
        self.key_is_down[code as usize]
    }

    // ---------- 广播与场景 ----------

    pub fn collect_broadcasts(&self) -> Vec<String> {
        let mut result: Vec<String> = Vec::new();
        for (stack, _) in self.all_stacks_and_owners() {
            walk_blocks(&stack, &mut |b| {
                let bb = b.borrow();
                if matches!(bb.op.as_str(), "broadcast:" | "doBroadcastAndWait" | "whenIReceive")
                {
                    if let Some(Arg::Literal(a)) = bb.args.first() {
                        let name = a.arg_value.to_string_value();
                        let is_costume = self
                            .stage
                            .borrow()
                            .index_of_costume_named(&name)
                            >= 0;
                        if !result.contains(&name) && !is_costume {
                            result.push(name);
                        }
                    }
                }
            });
        }
        result.sort();
        result
    }

    pub fn broadcast(&mut self, msg: &str, wait_flag: bool) {
        let first_time = self.active_thread().map(|t| t.first_time).unwrap_or(false);
        if first_time {
            let lower = msg.to_lowercase();
            let mut receivers = Vec::new();
            for (b, o) in self.all_stacks_and_owners() {
                let bb = b.borrow();
                if bb.op == "whenIReceive" {
                    if let Some(a) = bb.args.first() {
                        let val = a
                            .literal_value()
                            .map(|v| v.to_string_value())
                            .unwrap_or_default();
                        if val.to_lowercase() == lower {
                            receivers.push((b.clone(), o.clone()));
                        }
                    }
                }
            }
            let mut new_ids = Vec::new();
            for (b, o) in receivers {
                new_ids.push(self.restart_thread(&b, o));
            }
            if !wait_flag {
                return;
            }
            if let Some(t) = self.active_thread_mut() {
                t.waiting_threads = Some(new_ids);
                t.first_time = false;
            }
        }
        let waiting = self
            .active_thread()
            .and_then(|t| t.waiting_threads.clone())
            .unwrap_or_default();
        let done = waiting
            .iter()
            .all(|id| !self.threads.iter().any(|t| t.id == *id && t.block.is_some()));
        if done {
            if let Some(t) = self.active_thread_mut() {
                t.waiting_threads = None;
                t.first_time = true;
            }
        } else {
            self.yielded = true;
        }
    }

    pub fn start_scene(&mut self, scene_name: &str, wait_flag: bool) {
        let first_time = self.active_thread().map(|t| t.first_time).unwrap_or(false);
        if first_time {
            self.stage.borrow_mut().show_costume_named(scene_name);
            self.redraw();
            let mut receivers = Vec::new();
            for (b, o) in self.all_stacks_and_owners() {
                let bb = b.borrow();
                if bb.op == "whenSceneStarts" {
                    if let Some(a) = bb.args.first() {
                        let val = a
                            .literal_value()
                            .map(|v| v.to_string_value())
                            .unwrap_or_default();
                        if val == scene_name {
                            receivers.push((b.clone(), o.clone()));
                        }
                    }
                }
            }
            let mut new_ids = Vec::new();
            for (b, o) in receivers {
                new_ids.push(self.restart_thread(&b, o));
            }
            if !wait_flag {
                return;
            }
            if let Some(t) = self.active_thread_mut() {
                t.waiting_threads = Some(new_ids);
                t.first_time = false;
            }
        }
        let waiting = self
            .active_thread()
            .and_then(|t| t.waiting_threads.clone())
            .unwrap_or_default();
        let done = waiting
            .iter()
            .all(|id| !self.threads.iter().any(|t| t.id == *id && t.block.is_some()));
        if done {
            if let Some(t) = self.active_thread_mut() {
                t.waiting_threads = None;
                t.first_time = true;
            }
        } else {
            self.yielded = true;
        }
    }

    pub fn all_senders_of_broadcast(&self, msg: &str) -> Vec<ObjRef> {
        let mut res = Vec::new();
        for o in self.all_objects() {
            if self.sends_broadcast(&o, msg) {
                res.push(o);
            }
        }
        res
    }

    pub fn all_receivers_of_broadcast(&self, msg: &str) -> Vec<ObjRef> {
        let mut res = Vec::new();
        for o in self.all_objects() {
            if self.receives_broadcast(&o, msg) {
                res.push(o);
            }
        }
        res
    }

    fn sends_broadcast(&self, obj: &ObjRef, msg: &str) -> bool {
        let scripts = obj.borrow().scripts.clone();
        let mut found = false;
        for stack in scripts {
            walk_blocks(&stack, &mut |b| {
                let bb = b.borrow();
                if matches!(bb.op.as_str(), "broadcast:" | "doBroadcastAndWait") {
                    if let Some(Arg::Literal(a)) = bb.args.first() {
                        if a.arg_value.to_string_value() == msg {
                            found = true;
                        }
                    }
                }
            });
            if found {
                return true;
            }
        }
        false
    }

    fn receives_broadcast(&self, obj: &ObjRef, msg: &str) -> bool {
        let lower = msg.to_lowercase();
        let scripts = obj.borrow().scripts.clone();
        let mut found = false;
        for stack in scripts {
            walk_blocks(&stack, &mut |b| {
                let bb = b.borrow();
                if bb.op == "whenIReceive" {
                    if let Some(Arg::Literal(a)) = bb.args.first() {
                        if a.arg_value.to_string_value().to_lowercase() == lower {
                            found = true;
                        }
                    }
                }
            });
            if found {
                return true;
            }
        }
        false
    }

    // ---------- 计时器、传感器、提问 ----------

    pub fn timer(&self) -> f64 {
        (self.current_msecs - self.timer_base) / 1000.0
    }

    pub fn timer_reset(&mut self) {
        self.timer_base = self.current_msecs;
    }

    pub fn sound_level(&self) -> i32 {
        self.extension_state
            .iter()
            .find(|((ext, key), _)| ext == "microphone" && key == "level")
            .map(|(_, v)| *v as i32)
            .unwrap_or(0)
    }

    pub fn is_loud(&self) -> bool {
        self.sound_level() > 10
    }

    pub fn get_sensor(&self, name: &str) -> f64 {
        if name == "distance" {
            return self.get_distance() as f64;
        }
        if name == "tilt" {
            return self.get_tilt() as f64;
        }
        self.get_state_var("SensorBoard", name, 0.0)
    }

    fn get_distance(&self) -> i32 {
        let raw = self.get_state_var("WeDo", "distance", 0.0);
        if raw == 0.0 {
            return 0;
        }
        let v = (100.0 * (raw - 70.0) / 140.0).max(0.0).min(100.0);
        v as i32
    }

    fn get_tilt(&self) -> i32 {
        let raw = self.get_state_var("WeDo", "tilt", 0.0);
        if raw == 0.0 {
            return 0;
        }
        if raw < 49.0 {
            3
        } else if raw < 100.0 {
            2
        } else if raw < 154.0 {
            0
        } else if raw < 205.0 {
            1
        } else {
            1
        }
    }

    pub fn get_boolean_sensor(&self, name: &str) -> bool {
        if name == "button pressed" {
            return self.get_state_var("SensorBoard", "button", 1023.0) < 10.0;
        }
        if name.contains("connected") {
            let key = format!(
                "resistance-{}",
                name.chars().next().unwrap_or('A').to_string()
            );
            return self.get_state_var("SensorBoard", &key, 1023.0) < 10.0;
        }
        false
    }

    pub fn get_state_var(&self, ext: &str, key: &str, default: f64) -> f64 {
        self.extension_state
            .iter()
            .find(|((e, k), _)| e == ext && k == key)
            .map(|(_, v)| *v)
            .unwrap_or(default)
    }

    pub fn set_state_var(&mut self, ext: &str, key: &str, value: f64) {
        if let Some((_, v)) = self
            .extension_state
            .iter_mut()
            .find(|((e, k), _)| e == ext && k == key)
        {
            *v = value;
        } else {
            self.extension_state
                .push(((ext.to_string(), key.to_string()), value));
        }
    }

    pub fn get_time_string(&self, kind: &str) -> Value {
        let (year, month, date, dow, hour, minute, second) = current_wall_time();
        match kind {
            "hour" => Value::Number(hour as f64),
            "minute" => Value::Number(minute as f64),
            "second" => Value::Number(second as f64),
            "year" => Value::Number(year as f64),
            "month" => Value::Number(month as f64),
            "date" => Value::Number(date as f64),
            "day of week" => Value::Number(dow as f64),
            _ => Value::String(String::new()),
        }
    }

    pub fn show_ask_prompt(&mut self, prompt: &str) {
        self.ask_prompt = Some(prompt.to_string());
    }

    pub fn hide_ask_prompt(&mut self) {}

    pub fn ask_prompt_showing(&self) -> bool {
        self.ask_prompt.is_some()
    }

    pub fn answer_ask_prompt(&mut self, answer: &str) {
        self.last_answer = answer.to_string();
        self.ask_prompt = None;
    }

    pub fn clear_ask_prompts(&mut self) {
        self.ask_prompt = None;
    }

    // ---------- 克隆 ----------

    pub fn create_clone_of(&mut self, source: &ObjRef) -> Option<ObjRef> {
        if self.clone_count >= 300 {
            return None;
        }
        let original = source.borrow();
        if original.is_stage {
            return None;
        }
        let mut scripts = Vec::new();
        for s in &original.scripts {
            if let Some(Json::Array(items)) = BlockIO::stack_to_array(Some(s)) {
                if let Some(dup) = BlockIO::array_to_stack(&items, false) {
                    scripts.push(dup);
                }
            }
        }
        let variables = original
            .variables
            .iter()
            .map(|v| {
                let mut nv = v.clone();
                nv.watcher = None;
                nv
            })
            .collect();
        let lists = original
            .lists
            .iter()
            .map(|l| {
                let mut nl = l.borrow().clone();
                nl.watcher_id = None;
                nl.target_name = Some(original.obj_name.clone());
                Rc::new(std::cell::RefCell::new(nl))
            })
            .collect();
        let mut sp = original.sprite.clone().unwrap_or_default();
        sp.bubble = None;
        sp.pen_is_down = false;
        let clone_obj = ScratchObj {
            obj_name: original.obj_name.clone(),
            is_stage: false,
            variables,
            lists,
            scripts,
            sounds: original.sounds.clone(),
            costumes: original.costumes.clone(),
            current_costume_index: original.current_costume_index,
            volume: original.volume,
            instrument: original.instrument,
            filters: original.filters.clone(),
            is_clone: true,
            visible: original.visible,
            sprite: Some(sp),
            stage: None,
        };
        drop(original);
        let clone = Rc::new(std::cell::RefCell::new(clone_obj));
        self.obj_list.push(clone.clone());
        self.clone_count += 1;
        let hat_scripts: Vec<BlockRef> = clone
            .borrow()
            .scripts
            .iter()
            .filter(|b| b.borrow().op == "whenCloned")
            .cloned()
            .collect();
        for h in hat_scripts {
            self.start_thread_for_clone(&h, clone.clone());
        }
        Some(clone)
    }

    pub fn delete_clone(&mut self, target: &ObjRef) {
        if !target.borrow().is_clone {
            return;
        }
        self.obj_list.retain(|o| !Rc::ptr_eq(o, target));
        if self.clone_count > 0 {
            self.clone_count -= 1;
        }
        // 原版删除克隆会停止其线程；当前线程也需停止
        let active_is_target = self
            .active_thread()
            .map(|t| Rc::ptr_eq(&t.target, target))
            .unwrap_or(false);
        for t in &mut self.threads {
            if Rc::ptr_eq(&t.target, target) {
                t.stop();
            }
        }
        if active_is_target {
            self.yielded = true;
        }
    }

    /// 将当前精灵的所有现有 `is_clone` 副本移除（`deleteClones`）。
    pub fn delete_clones(&mut self) {
        let clones: Vec<ObjRef> = self
            .obj_list
            .iter()
            .filter(|o| o.borrow().is_clone)
            .cloned()
            .collect();
        for c in clones {
            self.delete_clone(&c);
        }
    }

    // ---------- 场景/背景 ----------

    pub fn scene_name(&self) -> String {
        self.stage
            .borrow()
            .current_costume()
            .map(|c| c.costume_name.clone())
            .unwrap_or_default()
    }

    pub fn background_index(&self) -> i32 {
        self.stage.borrow().costume_number()
    }

    pub fn show_background(&mut self, key: &Value) {
        let name = key.to_string_value();
        let index = match key {
            Value::Number(n) => *n,
            Value::String(s) => {
                let idx = self.stage.borrow().index_of_costume_named(s);
                if idx >= 0 {
                    idx as f64
                } else {
                    match s.trim().parse::<f64>() {
                        Ok(n) => n - 1.0,
                        Err(_) => return,
                    }
                }
            }
            _ => return,
        };
        let _ = name;
        self.stage.borrow_mut().show_costume(index);
    }

    pub fn next_background(&mut self) {
        let next = self.stage.borrow().current_costume_index + 1.0;
        self.stage.borrow_mut().show_costume(next);
    }

    /// 画布/舞台状态辅助：清空舞台造型到默认。
    pub fn clear_filters(&mut self, target: &ObjRef) {
        target.borrow_mut().filters = FilterPack::default();
    }

    pub fn set_filters_from_json(&mut self, target: &ObjRef, json: &Json) {
        let mut fp = FilterPack::default();
        if let Some(arr) = json.as_array() {
            let names = [
                "color", "fisheye", "whirl", "pixelate", "mosaic", "brightness", "ghost",
            ];
            for (i, n) in names.iter().enumerate() {
                if let Some(v) = arr.get(i).and_then(|v| v.as_f64()) {
                    fp.set(n, v);
                }
            }
        }
        target.borrow_mut().filters = fp;
    }

    pub fn stage_current_costume(&self) -> Option<ScratchCostume> {
        self.stage.borrow().current_costume().cloned()
    }
}

/// 简单本地时间转换（不引入 chrono；按 UTC 近似或系统时区偏移不可得）。
/// 返回 `(year, month(1-12), date, day_of_week(1=Sunday..7), hour, minute, second)`。
pub fn current_wall_time() -> (i32, i32, i32, i32, i32, i32, i32) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    civil_from_unix(secs)
}

pub fn civil_from_unix(secs: i64) -> (i32, i32, i32, i32, i32, i32, i32) {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let hour = (rem / 3600) as i32;
    let minute = ((rem % 3600) / 60) as i32;
    let second = (rem % 60) as i32;
    // Howard Hinnant civil_from_days
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as i64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    let month = m as i32;
    let date = d as i32;
    // 1970-01-01 是星期四；Scratch day of week 1=Sunday..7=Saturday
    let dow = ((days + 4).rem_euclid(7)) as i32 + 1;
    (year, month, date, dow, hour, minute, second)
}

/// 颜色辅助（供画笔/舞台效果共用）。
pub fn hsv_to_rgb(h: f64, s: f64, v: f64) -> i32 {
    Color::from_hsv(h, s, v)
}

impl Interpreter {
    pub fn scratch_mouse_x(&self) -> i32 {
        self.mouse_x as i32
    }

    pub fn scratch_mouse_y(&self) -> i32 {
        self.mouse_y as i32
    }

    pub fn clear_pen_strokes(&mut self) {
        if let Some(st) = self.stage.borrow_mut().stage.as_mut() {
            if st.pen_layer.width != 480 || st.pen_layer.height != 360 {
                st.pen_layer = crate::flash::BitmapData::new(480, 360);
            }
            for p in &mut st.pen_layer.pixels {
                *p = 0;
            }
            st.pen_activity = false;
        }
        self.redraw();
    }

    pub fn commit_pen_strokes(&mut self) {
        if let Some(st) = self.stage.borrow_mut().stage.as_mut() {
            st.pen_activity = false;
        }
    }

    pub fn set_tempo(&mut self, bpm: f64) {
        self.stage.borrow_mut().set_tempo(bpm);
    }

    pub fn scroll_align(&mut self, align: &str) {
        let (costume_w, costume_h, is_svg) = {
            let st = self.stage.borrow();
            match st.current_costume() {
                Some(c) => (c.width(), c.height(), c.is_svg()),
                None => (480.0, 360.0, false),
            }
        };
        let big_w = costume_w.max(480.0);
        let big_h = costume_h.max(360.0);
        let (xs, ys) = match align {
            "top-left" => (0.0, big_h - 360.0),
            "top-right" => (big_w - 480.0, big_h - 360.0),
            "middle" => (
                ((big_w - 480.0) / 2.0).floor(),
                ((big_h - 360.0) / 2.0).floor(),
            ),
            "bottom-left" => (0.0, 0.0),
            "bottom-right" => (big_w - 480.0, 0.0),
            _ => return,
        };
        let _ = is_svg;
        if let Some(st) = self.stage.borrow_mut().stage.as_mut() {
            st.x_scroll = xs;
            st.y_scroll = ys;
        }
    }

    pub fn scroll_right(&mut self, dx: f64) {
        let mut stage = self.stage.borrow_mut();
        let dims = stage
            .current_costume()
            .map(|c| (c.width().max(480.0), c.height().max(360.0)))
            .unwrap_or((480.0, 360.0));
        if let Some(st) = stage.stage.as_mut() {
            st.x_scroll += dx;
            normalize_scroll_dims(st, dims);
        }
    }

    pub fn scroll_up(&mut self, dy: f64) {
        let mut stage = self.stage.borrow_mut();
        let dims = stage
            .current_costume()
            .map(|c| (c.width().max(480.0), c.height().max(360.0)))
            .unwrap_or((480.0, 360.0));
        if let Some(st) = stage.stage.as_mut() {
            st.y_scroll += dy;
            normalize_scroll_dims(st, dims);
        }
    }

    pub fn set_video_state(&mut self, state: &str) {
        if let Some(st) = self.stage.borrow_mut().stage.as_mut() {
            if state == "off" {
                st.video_state = "off".to_string();
            } else {
                st.video_state = state.to_string();
            }
        }
    }

    pub fn set_video_transparency(&mut self, percent: f64) {
        let mut a = percent / 100.0;
        a = 1.0 - a.clamp(0.0, 1.0);
        if let Some(st) = self.stage.borrow_mut().stage.as_mut() {
            st.video_transparency = a;
        }
    }
}

fn normalize_scroll_dims(
    st: &mut crate::scratch::obj::StageData,
    dims: (f64, f64),
) {
    let (big_w, big_h) = dims;
    st.x_scroll %= big_w;
    st.y_scroll %= big_h;
    if st.x_scroll < 0.0 {
        st.x_scroll += big_w;
    }
    if st.y_scroll < 0.0 {
        st.y_scroll += big_h;
    }
}

// ---------- 舞台 Watcher（滑块）鼠标交互 ----------

impl Interpreter {
    /// 命中可见 Watcher（坐标是 480×360 舞台像素坐标，顶层优先）。
    pub fn watcher_hit_test(&self, stage_x: f64, stage_y: f64) -> Option<usize> {
        for (i, w) in self.watchers.iter().enumerate().rev() {
            if !w.visible {
                continue;
            }
            let (x, y, fw, fh) = if w.frame_visible {
                (w.x, w.y, w.frame.w as f64, w.frame.h as f64)
            } else {
                (
                    w.x + w.readout_x as f64,
                    w.y + w.readout_y as f64,
                    w.readout.frame.w as f64,
                    w.readout.frame.h as f64,
                )
            };
            if stage_x >= x && stage_x <= x + fw && stage_y >= y && stage_y <= y + fh {
                return Some(i);
            }
        }
        None
    }

    /// 对应 `Watcher.mouseDown`：只有 SLIDER_MODE 且局部 y > 20 进入拖拽。
    pub fn watcher_drag_begin(&mut self, idx: usize, stage_y: f64) -> bool {
        let Some(w) = self.watchers.get_mut(idx) else {
            return false;
        };
        if w.mode != crate::watchers::watcher::SLIDER_MODE || stage_y - w.y <= 20.0 {
            return false;
        }
        w.drag_begin();
        true
    }

    /// 对应 `Watcher.dragMove`：stage_x 为舞台像素坐标。
    pub fn watcher_drag_move(&mut self, idx: usize, stage_x: f64) {
        let Some(mut w) = self.watchers.get(idx).cloned() else {
            return;
        };
        let local_x = stage_x - w.x;
        w.drag_move(local_x, self);
        if let Some(slot) = self.watchers.get_mut(idx) {
            *slot = w;
        }
    }

    /// 对应 `Watcher.dragEnd`：未移动则按点击位置步进一次。
    pub fn watcher_drag_end(&mut self, idx: usize, stage_x: f64) {
        let Some(mut w) = self.watchers.get(idx).cloned() else {
            return;
        };
        let local_x = stage_x - w.x;
        w.drag_end(local_x, self);
        if let Some(slot) = self.watchers.get_mut(idx) {
            *slot = w;
        }
    }
}

#[cfg(test)]
mod watcher_interaction_tests {
    use super::*;
    use crate::value::Value;
    use crate::watchers::Watcher;

    #[test]
    fn watcher_slider_hit_drag_updates_variable() {
        let mut interp = Interpreter::new();
        let stage = interp.stage.clone();
        interp.set_var(&stage, "turnyness", Value::Number(0.0));
        let mut w = Watcher::new();
        w.init_for_var("Stage", "turnyness", true);
        w.set_slider_min_max(-45.0, 45.0, 0.0);
        w.set_mode(Watcher::SLIDER_MODE);
        w.x = 9.0;
        w.y = 68.0;
        w.fix_layout();
        let hit_x = w.x + w.slider_x as f64 + 4.0 + (w.slider_width as f64 - 10.0);
        let hit_w = w.frame.w as f64;
        interp.watchers.push(w);

        assert_eq!(interp.watcher_hit_test(9.0 + 30.0, 68.0 + 26.0), Some(0));
        assert!(interp.watcher_hit_test(9.0 + hit_w + 20.0, 68.0 + 26.0).is_none());
        // 非滑杆区（局部 y <= 20）不进入拖拽。
        assert!(!interp.watcher_drag_begin(0, 68.0 + 5.0));
        assert!(interp.watcher_drag_begin(0, 68.0 + 26.0));
        interp.watcher_drag_move(0, hit_x);
        interp.watcher_drag_end(0, hit_x);
        assert_eq!(
            interp.lookup_var(&stage, "turnyness"),
            Some(Value::Number(45.0))
        );
        assert_eq!(interp.watchers[0].readout.contents, "45");
    }
}
