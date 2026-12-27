//! `myas3.data.InsertingNewEvent`：`BindingModel.insertNew` 分发的可取消事件，
//! 监听者通过 `new_object` 提供要插入的对象。

use crate::myas3::Value;

/// 对应 AS3 的 `InsertingNewEvent`（事件名 `"insertingNew"`）。
pub struct InsertingNewEvent {
    pub event_type: String,
    pub bubbles: bool,
    pub cancelable: bool,
    pub new_object: Option<Value>,
    pub default_prevented: bool,
}

impl InsertingNewEvent {
    pub const INSERTING_NEW: &'static str = "insertingNew";

    pub fn new() -> Self {
        Self {
            event_type: Self::INSERTING_NEW.to_string(),
            bubbles: false,
            cancelable: false,
            new_object: None,
            default_prevented: false,
        }
    }

    pub fn prevent_default(&mut self) {
        self.default_prevented = true;
    }
}

impl Default for InsertingNewEvent {
    fn default() -> Self {
        Self::new()
    }
}