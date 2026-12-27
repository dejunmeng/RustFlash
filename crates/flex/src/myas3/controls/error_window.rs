//! `myas3.controls.ErrorWindow`：错误弹窗模型（`ErrorWindow.mxml`）。
//! 调试器模式下显示 `Error.getStackTrace()`，否则显示错误文本。

use crate::myas3::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct ErrorWindow {
    pub title: String,
    pub error_message: String,
}

impl ErrorWindow {
    pub const TITLE: &'static str = "程序运行发生错误";

    pub fn show(error: &Value, is_debugger: bool) -> Self {
        let error_message = if is_debugger {
            // AS3: `error is Error && Capabilities.isDebugger` 时取堆栈
            error
                .get_property("stackTrace")
                .as_str()
                .map(|s| s.to_string())
                .unwrap_or_else(|| error.display_string())
        } else {
            error.display_string()
        };
        Self {
            title: Self::TITLE.to_string(),
            error_message,
        }
    }
}

/// `RpcProgressWindow.mxml` 的静态描述：不定进度条。
#[derive(Clone, Debug, PartialEq)]
pub struct RpcProgressWindow {
    pub indeterminate: bool,
    pub label: String,
}

impl Default for RpcProgressWindow {
    fn default() -> Self {
        Self {
            indeterminate: true,
            label: "正在执行，请稍候...".to_string(),
        }
    }
}