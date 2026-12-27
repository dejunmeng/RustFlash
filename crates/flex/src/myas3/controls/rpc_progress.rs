//! `myas3.controls.RpcProgress`：RPC 调用进度跟踪。
//! 计数进行中的调用，首个调用延迟 `delay`（默认 200 ms）后弹出
//! [`RpcProgressWindow`]，全部完成时移除；`error` 隐藏进度并弹出
//! [`ErrorWindow`]。
//!
//! AS3 为静态类，本移植改为实例跟踪器（行为相同、便于测试）。

use super::error_window::ErrorWindow;
use crate::myas3::Value;

pub struct RpcProgress {
    pending_calls: i32,
    delay_ms: i32,
    showing: bool,
    timer_running: bool,
}

impl RpcProgress {
    pub fn new() -> Self {
        Self {
            pending_calls: 0,
            delay_ms: 200,
            showing: false,
            timer_running: false,
        }
    }

    pub fn pending_calls(&self) -> i32 {
        self.pending_calls
    }
    pub fn is_showing(&self) -> bool {
        self.showing
    }
    pub fn delay_ms(&self) -> i32 {
        self.delay_ms
    }
    pub fn set_delay(&mut self, value: i32) {
        if value >= 0 {
            self.delay_ms = value;
            if self.timer_running {
                // 重置并重启计时器（AS3: timer.reset(); timer.start()）
                self.timer_running = true;
            }
        }
    }

    /// 调用开始：第一个调用启动延迟计时器。
    pub fn show(&mut self) {
        self.pending_calls += 1;
        if self.pending_calls == 1 {
            self.timer_running = true;
        }
    }

    /// 计时器触发：有进行中的调用且尚未弹出时显示进度窗。
    pub fn show_later(&mut self) -> bool {
        if self.pending_calls > 0 && !self.showing {
            self.showing = true;
            return true;
        }
        false
    }

    /// 调用结束：最后一个调用移除进度窗。
    pub fn hide(&mut self) {
        self.pending_calls -= 1;
        if self.pending_calls == 0 && self.showing {
            self.showing = false;
        }
    }

    /// 出错：隐藏进度并生成错误窗。
    pub fn error(&mut self, err: &Value, is_debugger: bool) -> ErrorWindow {
        self.hide();
        ErrorWindow::show(err, is_debugger)
    }

    /// 对应 AS3 静态 `faultEventHandler` / `asyncResponderFaultFunction`。
    pub fn fault_event_handler(&mut self, fault: &Value, is_debugger: bool) -> ErrorWindow {
        self.error(fault, is_debugger)
    }
}

impl Default for RpcProgress {
    fn default() -> Self {
        Self::new()
    }
}