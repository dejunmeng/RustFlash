//! `interpreter/Interpreter.as` 核心调度循环的 Rust 移植。
//!
//! 说明：原版 `Interpreter` 依赖全局 `Scratch.app`；这里把运行期状态
//! （舞台、精灵列表、键盘/鼠标、计时器等）合并在同一个 `Interpreter`
//! 结构中，避免 Rust 借用图形成环。原版 `ScratchRuntime` 的方法在
//! `scratch/runtime.rs` 的另一个 `impl Interpreter` 块中实现。

use crate::blocks::BlockRef;
use crate::interpreter::thread::Thread;
use crate::json::Json;
use crate::scratch::{ObjRef, ScratchObj};
use crate::value::Value;
use std::cell::RefCell;
use std::rc::Rc;

pub struct Interpreter {
    pub current_msecs: f64,
    pub turbo_mode: bool,
    /// 当前活动线程在 `threads` 中的索引（原版 `activeThread`）。
    pub active_idx: Option<usize>,
    /// 非线程求值（如点击 reporter）时的临时目标。
    pub standalone_target: Option<ObjRef>,
    pub threads: Vec<Thread>,
    pub next_thread_id: u64,
    pub yielded: bool,
    pub call_count: i32,
    pub start_time: f64,
    pub do_redraw: bool,
    pub warp_thread: Option<u64>,
    pub warp_block: Option<BlockRef>,

    // ---- ScratchRuntime 状态 ----
    pub stage: ObjRef,
    /// 非克隆精灵 + 克隆精灵（对应 stagePane 中的 ScratchSprite 子对象顺序，
    /// 底部在下层）。
    pub obj_list: Vec<ObjRef>,
    pub mouse_x: f64,
    pub mouse_y: f64,
    pub mouse_down: bool,
    pub key_is_down: Vec<bool>,
    pub last_answer: String,
    pub timer_base: f64,
    pub recording: bool,
    pub frames: Vec<crate::flash::BitmapData>,
    pub clone_count: i32,
    pub edit_mode: bool,
    pub frame_rate: f64,
    /// 项目 `info`（全局变量/列表持久化与保存时回写）。
    pub info: Json,
    /// 当前提问提示文本（`AskPrompter`）。
    pub ask_prompt: Option<String>,
    /// 扩展状态变量（对应 `extensionManager.getStateVar/setStateVar`）。
    pub extension_state: Vec<((String, String), f64)>,
    /// 持久化存储（对应 `PersistenceManager`）。
    pub persistent_vars: Vec<(String, Value)>,
    /// 线程启动计数（测试/统计用，对应 `app.threadStarted()` 回调）。
    pub threads_started: i64,
    /// 调试/事件记录（例如 reporter 点击结果、场景切换）。
    pub trace_log: Vec<String>,
    /// 传感器/视频等外部服务的简单占位开关。
    pub extension_present: Vec<String>,
    /// `stopAll` 中声音播放器停止钩子（宿主可轮询该代数）。
    pub sound_stop_generation: u64,
    /// `Primitives.counter`（"COUNT"/"INCR_COUNT" 积木）。
    pub counter: i32,
    /// 伪随机数状态（xorshift64*）；避免依赖 std 随机源。
    pub rng_state: u64,
    /// `app.userUID`。
    pub user_uid: String,
    /// 声音/乐器/鼓事件记录（宿主播放与测试断言用）。
    pub sound_events: Vec<crate::scratch::sound::SoundEvent>,
    /// 视频/摄像头状态（简化占位）。
    pub video_motion: Vec<(String, String, f64)>,
    /// 舞台上的 Watcher 子对象（原版 stagePane.children 中的 Watcher）。
    pub watchers: Vec<crate::watchers::Watcher>,
    /// 单帧内的 `touchingColor:` / `color:sees:` 结果缓存：键为
    /// `(target 指针, target_color, stage_color)`。在 `redraw()` 和每次
    /// `step_runtime` 开始时清空，避免 `forever { if 颜色碰撞 }` 在同一帧
    /// 的 30 次解释器循环里重复做整块 ROI 渲染。
    pub touching_color_cache: Vec<(usize, Option<u32>, u32, bool)>,
}

impl Default for Interpreter {
    fn default() -> Self {
        Self::new()
    }
}

impl Interpreter {
    pub fn new() -> Self {
        Self::with_stage(ScratchObj::new_stage())
    }

    pub fn with_stage(stage: ObjRef) -> Self {
        let mut it = Self {
            current_msecs: 0.0,
            turbo_mode: false,
            active_idx: None,
            standalone_target: None,
            threads: Vec::new(),
            next_thread_id: 1,
            yielded: false,
            call_count: 0,
            start_time: 0.0,
            do_redraw: false,
            warp_thread: None,
            warp_block: None,
            stage,
            obj_list: Vec::new(),
            mouse_x: 0.0,
            mouse_y: 0.0,
            mouse_down: false,
            key_is_down: vec![false; 128],
            last_answer: String::new(),
            timer_base: 0.0,
            recording: false,
            frames: Vec::new(),
            clone_count: 0,
            edit_mode: false,
            frame_rate: 30.0,
            info: Json::object(),
            ask_prompt: None,
            extension_state: Vec::new(),
            persistent_vars: Vec::new(),
            threads_started: 0,
            trace_log: Vec::new(),
            extension_present: Vec::new(),
            sound_stop_generation: 0,
            counter: 0,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            user_uid: String::new(),
            sound_events: Vec::new(),
            video_motion: Vec::new(),
            watchers: Vec::new(),
            touching_color_cache: Vec::new(),
        };
        it.clear_key_down_array();
        it
    }

    /// 设置模拟时钟（毫秒）；挂钟驱动时由宿主传入单调时间。
    pub fn set_time_ms(&mut self, ms: f64) {
        self.current_msecs = ms;
    }

    pub fn advance_time_ms(&mut self, delta: f64) {
        self.current_msecs += delta;
    }

    pub fn active_thread(&self) -> Option<&Thread> {
        self.active_idx.and_then(|i| self.threads.get(i))
    }

    pub fn active_thread_mut(&mut self) -> Option<&mut Thread> {
        let i = self.active_idx?;
        self.threads.get_mut(i)
    }

    pub fn target_obj(&self) -> Option<ObjRef> {
        if let Some(t) = &self.active_thread().map(|t| t.target.clone()) {
            return Some(t.clone());
        }
        self.standalone_target.clone()
    }

    pub fn target_sprite(&self) -> Option<ObjRef> {
        let t = self.target_obj()?;
        if t.borrow().is_sprite() {
            Some(t)
        } else {
            None
        }
    }

    /// 返回 [0,1) 的伪随机数（对应 `Math.random()`）。
    pub fn next_random(&mut self) -> f64 {
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        let v = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (v >> 11) as f64 / ((1u64 << 53) as f64)
    }

    pub fn do_yield(&mut self) {
        self.yielded = true;
    }

    pub fn redraw(&mut self) {
        // 视觉状态变化后，颜色碰撞缓存立刻失效（turbo 模式下也失效）。
        self.touching_color_cache.clear();
        if !self.turbo_mode {
            self.do_redraw = true;
        }
    }

    pub fn thread_count(&self) -> usize {
        self.threads.len()
    }

    /// 点击 reporter / 切换脚本线程。若 `block` 是 reporter，返回其求值结果。
    pub fn toggle_thread(&mut self, block: &BlockRef, target: ObjRef) -> Option<Value> {
        if block.borrow().is_reporter {
            self.standalone_target = Some(target);
            self.active_idx = None;
            let v = self.eval_cmd(block);
            self.standalone_target = None;
            self.trace_log.push(v.to_string_value());
            return Some(v);
        }
        let mut was_running = false;
        self.threads.retain(|t| {
            let same = Rc::ptr_eq(&t.top_block, block) && Rc::ptr_eq(&t.target, &target);
            if same {
                was_running = true;
                false
            } else {
                true
            }
        });
        if was_running {
            block.borrow_mut().run_feedback = false;
            self.clear_warp_block();
        } else {
            block.borrow_mut().run_feedback = true;
            let id = self.alloc_thread_id();
            self.threads.push(Thread::new(id, block.clone(), target));
            self.threads_started += 1;
        }
        None
    }

    fn alloc_thread_id(&mut self) -> u64 {
        let id = self.next_thread_id;
        self.next_thread_id += 1;
        id
    }

    pub fn is_running(&self, block: &BlockRef, target: &ObjRef) -> bool {
        self.threads.iter().any(|t| {
            t.block.is_some() && Rc::ptr_eq(&t.top_block, block) && Rc::ptr_eq(&t.target, target)
        })
    }

    pub fn start_thread_for_clone(&mut self, block: &BlockRef, target: ObjRef) -> u64 {
        let id = self.alloc_thread_id();
        self.threads.push(Thread::new(id, block.clone(), target));
        id
    }

    /// `stopThreadsFor(target, exceptActive)`；保留线程槽位但置 `block = None`，
    /// 由 `step_threads` 统一清理，保证正在迭代的下标稳定。
    pub fn stop_threads_for(&mut self, target: &ObjRef, except_active: bool) {
        let active_id = self.active_thread().map(|t| t.id);
        for t in &mut self.threads {
            if except_active && Some(t.id) == active_id {
                continue;
            }
            if Rc::ptr_eq(&t.target, target) {
                t.stop();
            }
        }
        if !except_active {
            let active_target = self.active_thread().map(|t| t.target.clone());
            if let Some(at) = active_target {
                if Rc::ptr_eq(&at, target) {
                    self.yielded = true;
                }
            }
        }
    }

    pub fn restart_thread(&mut self, block: &BlockRef, target: ObjRef) -> u64 {
        let id = self.alloc_thread_id();
        let mut found = false;
        let mut new_thread = Some(Thread::new(id, block.clone(), target));
        for t in &mut self.threads {
            if Rc::ptr_eq(&t.top_block, block) && Rc::ptr_eq(&t.target, &new_thread.as_ref().unwrap().target) {
                *t = new_thread.take().unwrap();
                found = true;
                break;
            }
        }
        if !found {
            self.threads.push(new_thread.unwrap());
            block.borrow_mut().run_feedback = true;
            self.threads_started += 1;
        }
        id
    }

    pub fn clear_run_feedback(&mut self) {
        for (b, _) in self.all_stacks_and_owners() {
            b.borrow_mut().run_feedback = false;
        }
    }

    pub fn stop_all_threads(&mut self) {
        self.threads.clear();
        self.active_idx = None;
        self.standalone_target = None;
        self.clear_warp_block();
        self.clear_run_feedback();
        self.do_redraw = true;
    }

    /// `Interpreter.stepThreads`。`current_msecs` 不自动前进；单帧内的
    /// 时间预算按虚拟 1ms/批推进（见文档说明），保证确定性测试不会死循环。
    pub fn step_threads(&mut self) {
        self.start_time = self.current_msecs;
        if self.warp_thread.is_some() {
            self.run_warp_thread();
            return;
        }
        let budget = 0.9 * 1000.0 / self.frame_rate.max(1.0);
        self.do_redraw = false;
        if self.threads.is_empty() {
            return;
        }
        let mut virtual_elapsed = 0.0;
        while virtual_elapsed < budget && !self.do_redraw {
            let mut any_dead = false;
            let mut i = 0;
            while i < self.threads.len() {
                if self.threads[i].block.is_none() {
                    i += 1;
                    continue;
                }
                self.step_active_thread(i);
                if let Some(t) = self.threads.get(i) {
                    if t.block.is_none() {
                        any_dead = true;
                    }
                }
                if self.warp_thread.is_some() {
                    return;
                }
                i += 1;
            }
            if any_dead {
                let mut removed_active = false;
                let active_id = self.active_thread().map(|t| t.id);
                self.threads.retain(|t| {
                    if t.block.is_none() {
                        if Some(t.id) == active_id {
                            removed_active = true;
                        }
                        t.top_block.borrow_mut().run_feedback = false;
                        false
                    } else {
                        true
                    }
                });
                if removed_active {
                    self.active_idx = None;
                }
                if self.threads.is_empty() {
                    return;
                }
            }
            virtual_elapsed += 1.0;
        }
        self.active_idx = None;
    }

    pub fn step_active_thread(&mut self, idx: usize) {
        self.active_idx = Some(idx);
        if self.threads.get(idx).and_then(|t| t.block.clone()).is_none() {
            return;
        }
        self.yielded = false;
        self.call_count = 0;
        loop {
            let block = match self.threads.get(idx).and_then(|t| t.block.clone()) {
                Some(b) => b,
                None => return,
            };
            self.eval_cmd(&block);
            if self.yielded {
                return;
            }
            // activeThread.block = activeThread.block.nextBlock;
            let next = self
                .threads
                .get(idx)
                .and_then(|t| t.block.clone())
                .and_then(|b| b.borrow().next_block.clone());
            if let Some(t) = self.threads.get_mut(idx) {
                t.block = next;
            }
            loop {
                if self.threads.get(idx).and_then(|t| t.block.as_ref()).is_some() {
                    break;
                }
                let popped = self.threads.get_mut(idx).map(|t| t.pop_state()).unwrap_or(false);
                if !popped {
                    return;
                }
                if self.threads.get(idx).map(|t| t.is_loop).unwrap_or(false) {
                    return;
                }
                let restored_next = self
                    .threads
                    .get(idx)
                    .and_then(|t| t.block.clone())
                    .and_then(|b| b.borrow().next_block.clone());
                if let Some(t) = self.threads.get_mut(idx) {
                    t.block = restored_next;
                }
            }
        }
    }

    pub fn eval_cmd(&mut self, block: &BlockRef) -> Value {
        crate::primitives::dispatch(self, block)
    }

    /// 取第 `index` 个参数值（支持 reporter 递归求值）。
    pub fn arg(&mut self, block: &BlockRef, index: usize) -> Value {
        let (right_to_left, len) = {
            let b = block.borrow();
            (b.right_to_left, b.args.len())
        };
        let idx = if right_to_left {
            if len <= index {
                return Value::Number(0.0);
            }
            len - index - 1
        } else {
            index
        };
        let arg = block.borrow().args.get(idx).cloned();
        match arg {
            Some(crate::blocks::Arg::Literal(a)) => a.arg_value.clone(),
            Some(crate::blocks::Arg::Block(b)) => self.eval_cmd(&b),
            None => Value::Number(0.0),
        }
    }

    pub fn numarg(&mut self, block: &BlockRef, index: usize) -> f64 {
        let v = self.arg(block, index);
        v.to_number_or_zero()
    }

    pub fn boolarg(&mut self, block: &BlockRef, index: usize) -> bool {
        let v = self.arg(block, index);
        v.to_bool()
    }

    /// 对应 `Interpreter.startCmdList`：设置循环标志、压栈、初始化并立即求值首块。
    pub fn start_cmd_list(
        &mut self,
        block: Option<BlockRef>,
        is_loop: bool,
        args: Option<Vec<Value>>,
    ) {
        let idx = match self.active_idx {
            Some(i) => i,
            None => return,
        };
        let block = match block {
            Some(b) => b,
            None => {
                if is_loop {
                    self.yielded = true;
                }
                return;
            }
        };
        if let Some(t) = self.threads.get_mut(idx) {
            t.is_loop = is_loop;
            t.push_state_for_block(block.clone());
            if args.is_some() {
                t.args = args;
            }
        }
        self.eval_cmd(&block);
    }

    pub fn start_timer(&mut self, sec: f64) {
        let mut ms = 1000.0 * sec;
        if ms < 0.0 {
            ms = 0.0;
        }
        let now = self.current_msecs;
        if let Some(t) = self.active_thread_mut() {
            t.tmp = now + ms;
            t.first_time = false;
        }
        self.yielded = true;
    }

    pub fn check_timer(&mut self) -> bool {
        let now = self.current_msecs;
        let due = self
            .active_thread()
            .map(|t| now >= t.tmp)
            .unwrap_or(false);
        if due {
            if let Some(t) = self.active_thread_mut() {
                t.tmp = 0.0;
                t.sound_id = None;
                t.first_time = true;
            }
            true
        } else {
            self.yielded = true;
            false
        }
    }

    pub fn is_implemented(&self, op: &str) -> bool {
        crate::primitives::is_implemented(op)
    }

    pub fn run_warp_thread(&mut self) {
        let wid = match self.warp_thread {
            Some(w) => w,
            None => return,
        };
        let idx = match self.threads.iter().position(|t| t.id == wid) {
            Some(i) => i,
            None => {
                self.clear_warp_block();
                return;
            }
        };
        self.active_idx = Some(idx);
        if self.threads[idx].block.is_none() {
            self.clear_warp_block();
            return;
        }
        self.yielded = false;
        self.call_count = 0;
        let mut virtual_warp_ms = 0.0;
        let limit = 500.0;
        // 防死循环硬上限；原版依赖真实 getTimer 500ms。
        let mut hard_limit = 2_000_000u64;
        loop {
            if hard_limit == 0 {
                return;
            }
            hard_limit -= 1;
            virtual_warp_ms += 0.1;
            let block = match self.threads.get(idx).and_then(|t| t.block.clone()) {
                Some(b) => b,
                None => {
                    self.clear_warp_block();
                    return;
                }
            };
            self.eval_cmd(&block);
            if self.yielded {
                if virtual_warp_ms > limit {
                    return;
                }
                self.yielded = false;
                // 原版 `continue`：重新求值同一 block（若 yield 是 warp 切换等）。
                // 为避免没有状态变化的死循环，此处保持 active block 不变。
                continue;
            }
            let next = block.borrow().next_block.clone();
            if let Some(t) = self.threads.get_mut(idx) {
                t.block = next;
            }
            loop {
                if self.threads.get(idx).and_then(|t| t.block.as_ref()).is_some() {
                    break;
                }
                let popped = self.threads.get_mut(idx).map(|t| t.pop_state()).unwrap_or(false);
                if !popped {
                    return;
                }
                let restored = self.threads.get(idx).and_then(|t| t.block.clone());
                let is_end_warp = restored
                    .as_ref()
                    .map(|b| b.borrow().op == "EndWarp")
                    .unwrap_or(false);
                if is_end_warp {
                    self.clear_warp_block();
                    self.threads[idx].pop_state();
                    self.advance_to_next_block(idx);
                    return;
                }
                if self.threads.get(idx).map(|t| t.is_loop).unwrap_or(false) {
                    if virtual_warp_ms > limit {
                        return;
                    }
                    // 原版 `continue` 在 while 条件处退出：block 非空，回到外层循环。
                    break;
                }
                let restored_present = self.threads.get(idx).and_then(|t| t.block.clone());
                match restored_present {
                    Some(b) => {
                        let nb = b.borrow().next_block.clone();
                        self.threads[idx].block = nb;
                    }
                    None => return,
                }
            }
        }
    }

    fn advance_to_next_block(&mut self, idx: usize) {
        let next = self
            .threads
            .get(idx)
            .and_then(|t| t.block.clone())
            .and_then(|b| b.borrow().next_block.clone());
        if let Some(t) = self.threads.get_mut(idx) {
            t.block = next;
        }
        loop {
            if self.threads.get(idx).and_then(|t| t.block.as_ref()).is_some() {
                return;
            }
            let popped = self.threads.get_mut(idx).map(|t| t.pop_state()).unwrap_or(false);
            if !popped {
                return;
            }
            if self.threads.get(idx).map(|t| t.is_loop).unwrap_or(false) {
                return;
            }
            let next = self
                .threads
                .get(idx)
                .and_then(|t| t.block.clone())
                .and_then(|b| b.borrow().next_block.clone());
            if let Some(t) = self.threads.get_mut(idx) {
                t.block = next;
            }
        }
    }

    pub fn clear_warp_block(&mut self) {
        self.warp_thread = None;
        self.warp_block = None;
    }

    /// 创建 `EndWarp` 终止哨兵块（原版 `new Block("", "", 0, "EndWarp")`）。
    pub fn make_end_warp_block() -> BlockRef {
        Rc::new(RefCell::new(crate::blocks::Block::new(
            "", " ", 0, "EndWarp",
        )))
    }
}
