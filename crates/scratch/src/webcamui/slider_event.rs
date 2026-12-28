//! `webcamui/SliderEvent.as`：滑块值更新事件名称常量。

pub const UPDATE: &str = "update";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SliderEvent {
    pub event_type: String,
}

impl SliderEvent {
    pub fn new(event_type: impl Into<String>) -> Self {
        Self {
            event_type: event_type.into(),
        }
    }
    pub fn update() -> Self {
        Self::new(UPDATE)
    }
}
