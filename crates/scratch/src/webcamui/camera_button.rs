//! `webcamui/CameraButton.as`：摄像头「Take Picture / Redo」切换按钮。
//!
//! 原版继承 `uiwidgets.Button` 并回调两个函数；无 UI 事件框架，Rust 侧用
//! `trigger_click()` 返回应触发的回调类型（[`CameraClickAction`]）。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraClickAction {
    Ready,
    NotReady,
}

#[derive(Clone, Debug)]
pub struct CameraButton {
    pub ready: bool,
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub visible: bool,
}

impl CameraButton {
    pub fn new() -> Self {
        Self {
            ready: true,
            label: "Take Picture".to_string(),
            x: 0.0,
            y: 0.0,
            visible: true,
        }
    }

    pub fn set_ready(&mut self, ready: bool) {
        self.ready = ready;
        self.label = if ready {
            "Take Picture".to_string()
        } else {
            "Redo".to_string()
        };
    }

    /// 对应 `triggerClick()`：根据点击前的 `ready` 返回回调，再翻转状态。
    pub fn trigger_click(&mut self) -> CameraClickAction {
        let action = if self.ready {
            CameraClickAction::Ready
        } else {
            CameraClickAction::NotReady
        };
        self.set_ready(!self.ready);
        action
    }
}

impl Default for CameraButton {
    fn default() -> Self {
        Self::new()
    }
}
