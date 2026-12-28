//! `interpreter/Thread.as` + `StackFrame` 的 Rust 移植。

use crate::blocks::BlockRef;
use crate::scratch::ObjRef;
use crate::value::Value;

#[derive(Clone, Debug)]
pub struct StackFrame {
    pub block: Option<BlockRef>,
    pub is_loop: bool,
    pub args: Option<Vec<Value>>,
    pub first_time: bool,
    pub tmp: f64,
    pub list: Option<Vec<Value>>,
    pub loop_var: Option<(ObjRef, String)>,
}

#[derive(Clone)]
pub struct Thread {
    pub id: u64,
    pub top_block: BlockRef,
    pub target: ObjRef,
    pub stack: Vec<StackFrame>,
    pub block: Option<BlockRef>,
    pub is_loop: bool,
    pub args: Option<Vec<Value>>,
    pub first_time: bool,
    pub tmp: f64,
    pub list: Option<Vec<Value>>,
    pub loop_var: Option<(ObjRef, String)>,
    /// `tmpObj`：`doBroadcastAndWait` / `startScene` 等待的线程 id。
    pub waiting_threads: Option<Vec<u64>>,
    /// `tmpObj` 作为声音播放器的简化标记（等待时长或停止）。
    pub sound_id: Option<u64>,
    /// `glide` 的 `tmpObj` 数组：[start_ms, duration_ms, x0, y0, x1, y1]
    pub glide: Option<[f64; 6]>,
}

impl Thread {
    pub fn new(id: u64, top_block: BlockRef, target: ObjRef) -> Self {
        let mut t = Self {
            id,
            top_block: top_block.clone(),
            target,
            stack: Vec::new(),
            block: None,
            is_loop: false,
            args: None,
            first_time: true,
            tmp: 0.0,
            list: None,
            loop_var: None,
            waiting_threads: None,
            sound_id: None,
            glide: None,
        };
        t.init_for_block(Some(top_block));
        t
    }

    pub fn push_state_for_block(&mut self, block: BlockRef) {
        // 原版 StackFrame 的字段是动态对象；空栈时先扩容再写入。
        self.stack.push(StackFrame {
            block: self.block.clone(),
            is_loop: self.is_loop,
            args: self.args.clone(),
            first_time: self.first_time,
            tmp: self.tmp,
            list: self.list.clone(),
            loop_var: self.loop_var.clone(),
        });
        self.init_for_block(Some(block));
    }

    pub fn pop_state(&mut self) -> bool {
        match self.stack.pop() {
            Some(frame) => {
                self.block = frame.block;
                self.is_loop = frame.is_loop;
                self.args = frame.args;
                self.first_time = frame.first_time;
                self.tmp = frame.tmp;
                self.list = frame.list;
                self.loop_var = frame.loop_var;
                true
            }
            None => false,
        }
    }

    pub fn stack_empty(&self) -> bool {
        self.stack.is_empty()
    }

    pub fn stop(&mut self) {
        self.block = None;
        self.stack.clear();
    }

    pub fn init_for_block(&mut self, block: Option<BlockRef>) {
        self.block = block;
        self.is_loop = false;
        self.first_time = true;
        self.tmp = 0.0;
        self.list = None;
        self.loop_var = None;
    }

    /// 对应 `Thread.returnFromProcedure`：沿栈向上找最近的 `CALL` 帧并弹出到它。
    pub fn return_from_procedure(&mut self) -> bool {
        for i in (0..self.stack.len()).rev() {
            let is_call = self.stack[i]
                .block
                .as_ref()
                .map(|b| b.borrow().op == crate::specs::CALL)
                .unwrap_or(false);
            if is_call {
                self.stack.truncate(i + 1);
                self.pop_state();
                return true;
            }
        }
        false
    }
}
