//! flexlib.mdi.events：MDI 事件数据载体。
//!
//! 对齐 Legacy：`MDIWindowEvent` / `MDIManagerEvent` 均继承 `Event`
//! （`cancelable = true`），`MDIEffectEvent` 继承 `EffectEvent` 并携带
//! 对应的 `mdiEventType` 与涉及的窗口列表。Rust 侧以结构化字段保存
//! 事件类型、窗口标题与可选的完整窗口快照，不依赖显示列表。

use crate::flexlib::containers::MDIWindow;
use crate::flexlib::mdi::effect_classes::MDIGroupEffectItem;
use crate::flexlib::mdi::effects::MDIEffectPlan;

/// 窗口级事件（对应 `flexlib.mdi.events.MDIWindowEvent`）。
#[derive(Clone, Debug)]
pub struct MDIWindowEvent {
    pub event_type: String,
    pub window_title: String,
    pub window: Option<MDIWindow>,
    pub resize_handle: Option<String>,
    pub bubbles: bool,
    pub cancelable: bool,
}

impl MDIWindowEvent {
    pub const MINIMIZE: &'static str = "minimize";
    pub const RESTORE: &'static str = "restore";
    pub const MAXIMIZE: &'static str = "maximize";
    pub const CLOSE: &'static str = "close";
    pub const FOCUS_START: &'static str = "focusStart";
    pub const FOCUS_END: &'static str = "focusEnd";
    pub const DRAG_START: &'static str = "dragStart";
    pub const DRAG: &'static str = "drag";
    pub const DRAG_END: &'static str = "dragEnd";
    pub const RESIZE_START: &'static str = "resizeStart";
    pub const RESIZE: &'static str = "resize";
    pub const RESIZE_END: &'static str = "resizeEnd";

    pub const EVENT_NAME: &'static str = "mdiWindowEvent";

    pub fn new(
        event_type: impl Into<String>,
        window: Option<MDIWindow>,
        resize_handle: Option<String>,
        bubbles: bool,
    ) -> Self {
        Self {
            event_type: event_type.into(),
            window_title: window.as_ref().map(|w| w.title.clone()).unwrap_or_default(),
            window,
            resize_handle,
            bubbles,
            cancelable: true,
        }
    }

    /// 由窗口快照构造（记录标题，便于无窗口时仍可识别来源）。
    pub fn for_window(event_type: impl Into<String>, window: &MDIWindow) -> Self {
        Self::new(event_type, Some(window.clone()), None, false)
    }

    pub fn with_resize_handle(mut self, handle: impl Into<String>) -> Self {
        self.resize_handle = Some(handle.into());
        self
    }

    pub fn with_bubbles(mut self, bubbles: bool) -> Self {
        self.bubbles = bubbles;
        self
    }

    /// 对应 Legacy `clone()`：复制全部字段。
    pub fn clone_event(&self) -> Self {
        self.clone()
    }
}


fn window_eq(a: &Option<MDIWindow>, b: &Option<MDIWindow>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => x.title == y.title && x.rect() == y.rect() && x.minimized == y.minimized && x.maximized == y.maximized,
        _ => false,
    }
}

impl PartialEq for MDIWindowEvent {
    fn eq(&self, other: &Self) -> bool {
        self.event_type == other.event_type
            && self.window_title == other.window_title
            && window_eq(&self.window, &other.window)
            && self.resize_handle == other.resize_handle
            && self.bubbles == other.bubbles
            && self.cancelable == other.cancelable
    }
}

impl PartialEq for MDIManagerEvent {
    fn eq(&self, other: &Self) -> bool {
        self.event_type == other.event_type
            && self.window_title == other.window_title
            && window_eq(&self.window, &other.window)
            && self.effect == other.effect
            && self.effect_items == other.effect_items
            && self.resize_handle == other.resize_handle
            && self.bubbles == other.bubbles
            && self.cancelable == other.cancelable
    }
}

/// 管理器级事件（对应 `flexlib.mdi.events.MDIManagerEvent`）。
#[derive(Clone, Debug)]
pub struct MDIManagerEvent {
    pub event_type: String,
    pub window_title: String,
    pub window: Option<MDIWindow>,
    pub effect: Option<MDIEffectPlan>,
    pub effect_items: Vec<MDIGroupEffectItem>,
    pub resize_handle: Option<String>,
    pub bubbles: bool,
    pub cancelable: bool,
}

impl MDIManagerEvent {
    pub const WINDOW_ADD: &'static str = "windowAdd";
    pub const WINDOW_MINIMIZE: &'static str = "windowMinimize";
    pub const WINDOW_RESTORE: &'static str = "windowRestore";
    pub const WINDOW_MAXIMIZE: &'static str = "windowMaximize";
    pub const WINDOW_CLOSE: &'static str = "windowClose";
    pub const WINDOW_FOCUS_START: &'static str = "windowFocusStart";
    pub const WINDOW_FOCUS_END: &'static str = "windowFocusEnd";
    pub const WINDOW_DRAG_START: &'static str = "windowDragStart";
    pub const WINDOW_DRAG: &'static str = "windowDrag";
    pub const WINDOW_DRAG_END: &'static str = "windowDragEnd";
    pub const WINDOW_RESIZE_START: &'static str = "windowResizeStart";
    pub const WINDOW_RESIZE: &'static str = "windowResize";
    pub const WINDOW_RESIZE_END: &'static str = "windowResizeEnd";
    pub const CASCADE: &'static str = "cascade";
    pub const TILE: &'static str = "tile";

    pub const EVENT_NAME: &'static str = "mdiManagerEvent";

    pub fn new(
        event_type: impl Into<String>,
        window: Option<MDIWindow>,
        effect: Option<MDIEffectPlan>,
        effect_items: Vec<MDIGroupEffectItem>,
        resize_handle: Option<String>,
        bubbles: bool,
    ) -> Self {
        Self {
            event_type: event_type.into(),
            window_title: window.as_ref().map(|w| w.title.clone()).unwrap_or_default(),
            window,
            effect,
            effect_items,
            resize_handle,
            bubbles,
            cancelable: true,
        }
    }

    /// 由窗口快照构造（无效果计划与效果项）。
    pub fn for_window(event_type: impl Into<String>, window: &MDIWindow) -> Self {
        Self::new(event_type, Some(window.clone()), None, Vec::new(), None, false)
    }

    /// 平铺/层叠事件：携带布局效果项。
    pub fn with_items(
        event_type: impl Into<String>,
        effect_items: Vec<MDIGroupEffectItem>,
    ) -> Self {
        Self::new(event_type, None, None, effect_items, None, false)
    }

    pub fn with_resize_handle(mut self, handle: impl Into<String>) -> Self {
        self.resize_handle = Some(handle.into());
        self
    }

    pub fn with_effect(mut self, effect: MDIEffectPlan) -> Self {
        self.effect = Some(effect);
        self
    }

    /// 对应 Legacy `clone()`。
    pub fn clone_event(&self) -> Self {
        self.clone()
    }
}

/// 效果开始/结束事件（对应 `flexlib.mdi.events.MDIEffectEvent`）。
#[derive(Clone, Debug, PartialEq)]
pub struct MDIEffectEvent {
    pub event_type: String,
    pub mdi_event_type: String,
    pub windows: Vec<String>,
}

impl MDIEffectEvent {
    pub const EFFECT_START: &'static str = "effectStart";
    pub const EFFECT_END: &'static str = "effectEnd";

    pub const EVENT_NAME: &'static str = "mdiEffectEvent";

    pub fn new(
        event_type: impl Into<String>,
        mdi_event_type: impl Into<String>,
        windows: Vec<String>,
    ) -> Self {
        Self {
            event_type: event_type.into(),
            mdi_event_type: mdi_event_type.into(),
            windows,
        }
    }

    /// 由窗口标题列表构造。
    pub fn for_windows(
        event_type: impl Into<String>,
        mdi_event_type: impl Into<String>,
        windows: Vec<&str>,
    ) -> Self {
        Self::new(event_type, mdi_event_type, windows.into_iter().map(|s| s.to_string()).collect())
    }
}