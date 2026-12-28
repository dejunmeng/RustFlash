//! `primitives/Primitives.as`（算术/运算/clone/counter）以及
//! `interpreter/Interpreter.as` 的循环/调用原语移植。

use super::as3_round;
use crate::blocks::BlockRef;
use crate::interpreter::Interpreter;
use crate::value::Value;

impl Interpreter {
    pub(super) fn dispatch_list(&mut self, op: &str, block: &BlockRef) -> Value {
        crate::primitives::list_prims::dispatch_list(self, op, block)
    }

    pub(super) fn dispatch_looks(&mut self, op: &str, block: &BlockRef) -> Value {
        crate::primitives::looks_prims::dispatch_looks(self, op, block)
    }

    pub(super) fn dispatch_motion_and_pen(&mut self, op: &str, block: &BlockRef) -> Value {
        crate::primitives::motion_and_pen_prims::dispatch_motion_and_pen(self, op, block)
    }

    pub(super) fn dispatch_sensing(&mut self, op: &str, block: &BlockRef) -> Value {
        crate::primitives::sensing_prims::dispatch_sensing(self, op, block)
    }

    pub(super) fn dispatch_sound(&mut self, op: &str, block: &BlockRef) -> Value {
        crate::primitives::sound_prims::dispatch_sound(self, op, block)
    }

    pub(super) fn dispatch_midi(&mut self, op: &str, block: &BlockRef) -> Value {
        crate::primitives::midi_prims::dispatch_midi(self, op, block)
    }

    pub(super) fn dispatch_video_motion(&mut self, op: &str, block: &BlockRef) -> Value {
        crate::primitives::video_motion_prims::dispatch_video_motion(self, op, block)
    }

    pub(super) fn dispatch_wedo(&mut self, op: &str, block: &BlockRef) -> Value {
        crate::primitives::wedo_prims::dispatch_wedo(self, op, block)
    }

    // ---------- 控制原语 ----------

    pub fn prim_noop(&mut self, _block: &BlockRef) {}

    pub fn prim_wait(&mut self, block: &BlockRef) {
        let first_time = self
            .active_thread()
            .map(|t| t.first_time)
            .unwrap_or(false);
        if first_time {
            let secs = self.numarg(block, 0);
            self.start_timer(secs);
            self.redraw();
        } else {
            self.check_timer();
        }
    }

    pub fn prim_repeat(&mut self, block: &BlockRef) {
        let first_time = self
            .active_thread()
            .map(|t| t.first_time)
            .unwrap_or(false);
        if first_time {
            let n = as3_round(self.arg(block, 0).to_number()).max(0.0);
            if let Some(t) = self.active_thread_mut() {
                t.tmp = n;
                t.first_time = false;
            }
        }
        let tmp = self.active_thread().map(|t| t.tmp).unwrap_or(0.0);
        if tmp > 0.0 {
            if let Some(t) = self.active_thread_mut() {
                t.tmp -= 1.0;
            }
            let sub = block.borrow().sub_stack1.clone();
            self.start_cmd_list(sub, true, None);
        } else if let Some(t) = self.active_thread_mut() {
            t.first_time = true;
        }
    }

    /// `for each %m.varName in %s`。注意原版反编译代码里循环索引有两次自增的
    /// 可疑表达式；这里按 Scratch 2 实际语义逐项取值（文档标注）。
    pub fn prim_for_loop(&mut self, block: &BlockRef) {
        let first_time = self
            .active_thread()
            .map(|t| t.first_time)
            .unwrap_or(false);
        if first_time {
            let var_name = self.arg(block, 0);
            if !matches!(var_name, Value::String(_)) {
                return;
            }
            let mut list: Vec<Value> = Vec::new();
            let arg1 = self.arg(block, 1);
            match &arg1 {
                Value::Array(a) => list = a.clone(),
                Value::String(s) => {
                    let n = crate::value::string_to_number(s);
                    if !n.is_nan() {
                        let iv = n as i32;
                        if iv >= 1 {
                            list = (1..=iv).map(|i| Value::Number(i as f64)).collect();
                        }
                    }
                }
                Value::Number(n) if !n.is_nan() => {
                    let iv = *n as i32;
                    if iv >= 1 {
                        list = (1..=iv).map(|i| Value::Number(i as f64)).collect();
                    }
                }
                _ => {}
            }
            let target = self.target_obj();
            let loop_var = target.map(|t| {
                self.lookup_or_create_var_ref(&t, &var_name.to_string_value())
            });
            if let Some(t) = self.active_thread_mut() {
                t.loop_var = loop_var;
                t.list = Some(list);
                t.tmp = 0.0;
                t.first_time = false;
            }
        }
        let (tmp, list_len) = self
            .active_thread()
            .map(|t| {
                (
                    t.tmp,
                    t.list.as_ref().map(|l| l.len()).unwrap_or(0),
                )
            })
            .unwrap_or((0.0, 0));
        if (tmp as usize) < list_len {
            let idx = tmp as usize;
            let val = self
                .active_thread()
                .and_then(|t| t.list.as_ref().and_then(|l| l.get(idx).cloned()))
                .unwrap_or(Value::Number(0.0));
            let loop_var = self.active_thread().and_then(|t| t.loop_var.clone());
            if let Some((owner, name)) = loop_var {
                if let Some(v) = owner.borrow_mut().own_var_mut(&name) {
                    v.value = val;
                }
            }
            if let Some(t) = self.active_thread_mut() {
                t.tmp += 1.0;
            }
            let sub = block.borrow().sub_stack1.clone();
            self.start_cmd_list(sub, true, None);
        } else if let Some(t) = self.active_thread_mut() {
            t.loop_var = None;
            t.list = None;
            t.first_time = true;
        }
    }

    pub fn prim_call(&mut self, block: &BlockRef) {
        self.call_count += 1;
        if self.call_count > 100 {
            self.do_yield();
            return;
        }
        let target = match self.target_obj() {
            Some(t) => t,
            None => return,
        };
        let spec = block.borrow().spec.clone();
        let proc = match target.borrow().lookup_procedure(&spec) {
            Some(p) => p,
            None => return,
        };
        let warp = proc.borrow().warp_proc_flag;
        if warp && self.warp_thread.is_none() {
            let active_id = self.active_thread().map(|t| t.id);
            if let Some(id) = active_id {
                let end_warp = Interpreter::make_end_warp_block();
                if let Some(idx) = self.active_idx {
                    if let Some(t) = self.threads.get_mut(idx) {
                        t.push_state_for_block(end_warp);
                    }
                }
                self.warp_thread = Some(id);
                self.yielded = true;
            }
        }
        let argc = proc.borrow().parameter_names.len();
        let mut call_args = Vec::with_capacity(argc);
        for i in 0..argc {
            call_args.push(self.arg(block, i));
        }
        self.start_cmd_list(Some(proc), false, Some(call_args));
    }

    pub fn prim_stop(&mut self, block: &BlockRef) {
        let v = self.arg(block, 0).to_string_value();
        match v.as_str() {
            "all" => {
                self.stop_all();
                self.do_yield();
            }
            "this script" => {
                self.prim_return(block);
            }
            "other scripts in sprite" | "other scripts in stage" => {
                if let Some(target) = self.target_obj() {
                    self.stop_threads_for(&target, true);
                }
            }
            _ => {}
        }
    }

    pub fn prim_return(&mut self, _block: &BlockRef) {
        let idx = match self.active_idx {
            Some(i) => i,
            None => return,
        };
        let returned = self
            .threads
            .get_mut(idx)
            .map(|t| t.return_from_procedure())
            .unwrap_or(false);
        if !returned {
            if let Some(t) = self.threads.get_mut(idx) {
                t.stop();
            }
            self.yielded = true;
        }
    }

    pub fn prim_get_param(&mut self, block: &BlockRef) -> Value {
        let idx = self.active_idx;
        let mut parameter_index = block.borrow().parameter_index.get();
        if parameter_index < 0 {
            let top = self
                .threads
                .get(idx.unwrap_or(0))
                .or_else(|| self.active_thread())
                .map(|t| t.top_block.clone());
            if let Some(top) = top {
                let names = top.borrow().parameter_names.clone();
                let spec = block.borrow().spec.clone();
                parameter_index = names
                    .iter()
                    .position(|n| *n == spec)
                    .map(|i| i as i32)
                    .unwrap_or(-1);
                block.borrow().parameter_index.set(parameter_index);
            }
            if parameter_index < 0 {
                return Value::Number(0.0);
            }
        }
        let idx = match idx {
            Some(i) => i,
            None => return Value::Number(0.0),
        };
        let args = self.threads.get(idx).and_then(|t| t.args.clone());
        match args {
            Some(a) if (parameter_index as usize) < a.len() => {
                a[parameter_index as usize].clone()
            }
            _ => Value::Number(0.0),
        }
    }

    // ---------- 运算原语 ----------

    pub fn prim_random(&mut self, block: &BlockRef) -> Value {
        let a = self.numarg(block, 0);
        let b = self.numarg(block, 1);
        let lo = if a <= b { a } else { b };
        let hi = if a <= b { b } else { a };
        if lo == hi {
            return Value::Number(lo);
        }
        let is_int = lo.fract() == 0.0 && hi.fract() == 0.0;
        let r = self.next_random();
        if is_int {
            // AS3: lo + int(Math.random() * ((hi + 1) - lo))
            Value::Number(lo + (r * ((hi + 1.0) - lo)).trunc())
        } else {
            Value::Number(r * (hi - lo) + lo)
        }
    }

    pub fn prim_letter_of(&mut self, block: &BlockRef) -> Value {
        let s = self.arg(block, 1).to_string_value();
        let index = self.numarg(block, 0) - 1.0;
        // AS3 charAt 把索引截断为整数（未做 Math.round）。
        let idx = index.trunc() as i64;
        let len = super::utf16_len(&s) as i64;
        if idx < 0 || idx >= len {
            return Value::String(String::new());
        }
        Value::String(super::utf16_char_at(&s, idx))
    }

    pub fn prim_modulo(&mut self, block: &BlockRef) -> Value {
        let a = self.numarg(block, 0);
        let b = self.numarg(block, 1);
        let mut r = a % b;
        if r < 0.0 {
            r += b;
        }
        Value::Number(r)
    }

    pub fn prim_math_function(&mut self, block: &BlockRef) -> Value {
        let func = self.arg(block, 0).to_string_value();
        let n = self.numarg(block, 1);
        let r = match func.as_str() {
            "abs" => n.abs(),
            "floor" => n.floor(),
            "ceiling" => n.ceil(),
            "int" => n - n % 1.0,
            "sqrt" => n.sqrt(),
            "sin" => (std::f64::consts::PI * n / 180.0).sin(),
            "cos" => (std::f64::consts::PI * n / 180.0).cos(),
            "tan" => (std::f64::consts::PI * n / 180.0).tan(),
            "asin" => n.asin() * 180.0 / std::f64::consts::PI,
            "acos" => n.acos() * 180.0 / std::f64::consts::PI,
            "atan" => n.atan() * 180.0 / std::f64::consts::PI,
            "ln" => n.ln(),
            "log" => n.log10(),
            "e ^" => n.exp(),
            "10 ^" => (n * std::f64::consts::LN_10).exp(),
            _ => 0.0,
        };
        Value::Number(r)
    }

    pub fn prim_create_clone_of(&mut self, block: &BlockRef) {
        let name = self.arg(block, 0).to_string_value();
        let source = match self.sprite_named(&name) {
            Some(s) => s,
            None => return,
        };
        // 原版判断 `cloneCount > MaxCloneCount`（300），即允许 301 个克隆。
        if self.clone_count > 300 {
            return;
        }
        let caller_pos = self
            .target_sprite()
            .and_then(|t| t.borrow().sprite.as_ref().map(|s| (s.scratch_x, s.scratch_y)));
        let clone = match self.create_clone_of(&source) {
            Some(c) => c,
            None => return,
        };
        if let Some(sp) = clone.borrow_mut().sprite.as_mut() {
            if let Some((x, y)) = caller_pos {
                sp.scratch_x = x;
                sp.scratch_y = y;
            } else {
                sp.scratch_x = 0.0;
                sp.scratch_y = 0.0;
            }
        }
        // 原版把克隆插到源精灵所在索引（在源精灵下方）；这里调整顺序。
        let clone_pos = self
            .obj_list
            .iter()
            .position(|o| std::rc::Rc::ptr_eq(o, &clone));
        let source_pos = self
            .obj_list
            .iter()
            .position(|o| std::rc::Rc::ptr_eq(o, &source));
        if let (Some(cp), Some(sp)) = (clone_pos, source_pos) {
            if cp > sp {
                let c = self.obj_list.remove(cp);
                self.obj_list.insert(sp, c);
            }
        }
    }

    pub fn prim_delete_clone(&mut self, _block: &BlockRef) {
        let target = match self.target_sprite() {
            Some(t) => t,
            None => return,
        };
        if !target.borrow().is_clone {
            return;
        }
        if let Some(sp) = target.borrow_mut().sprite.as_mut() {
            sp.bubble = None;
        }
        self.delete_clone(&target);
    }
}
