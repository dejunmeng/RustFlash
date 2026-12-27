//! flexlib.events：事件数据载体（非 AVM2）。

use super::controls::Area;

/// 对应 Legacy `flexlib.events.ImageMapEvent`：形状鼠标事件载体，
/// 携带 `href`、命中的 `area`（`item`）与链接目标 `linkTarget`。
/// Legacy 构造签名 `(type, bubbles=false, cancelable=false, href, item, target)`。
#[derive(Clone, Debug, PartialEq)]
pub struct ImageMapEvent {
    /// 事件类型：见 `SHAPE_*` 常量。
    pub kind: String,
    pub bubbles: bool,
    pub cancelable: bool,
    pub href: String,
    pub item: Option<Area>,
    pub link_target: String,
    /// 命中形状在 `ImageMap.map` 中的索引（与 Legacy `doDispatchEvent` 的子索引一致）。
    pub hotspot_index: usize,
}

impl ImageMapEvent {
    pub const SHAPE_CLICK: &'static str = "shapeClick";
    pub const SHAPE_DOUBLECLICK: &'static str = "shapeDoubleClick";
    pub const SHAPE_OVER: &'static str = "shapeOver";
    pub const SHAPE_OUT: &'static str = "shapeOut";
    pub const SHAPE_DOWN: &'static str = "shapeDown";
    pub const SHAPE_UP: &'static str = "shapeUp";

    pub fn new(
        kind: impl Into<String>,
        href: impl Into<String>,
        item: Option<Area>,
        link_target: impl Into<String>,
        hotspot_index: usize,
    ) -> Self {
        Self {
            kind: kind.into(),
            bubbles: false,
            cancelable: false,
            href: href.into(),
            item,
            link_target: link_target.into(),
            hotspot_index,
        }
    }

    /// 按 Legacy `doDispatchEvent` 从 `area` 构造：`href`/`target` 缺省为空串。
    pub fn from_area(kind: &str, hotspot_index: usize, area: &Area) -> Self {
        Self {
            kind: kind.to_string(),
            bubbles: false,
            cancelable: false,
            href: area.href.clone(),
            item: Some(area.clone()),
            link_target: area.target.clone(),
            hotspot_index,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SuperTabEvent {
    pub event_type: String,
    pub tab_index: usize,
    pub tab: String,
    pub bubbles: bool,
    pub cancelable: bool,
}

impl SuperTabEvent {
    pub const TAB_CLOSE: &'static str = "tabClose";
    pub const TAB_UPDATED: &'static str = "tabUpdated";
    pub const EVENT_NAME: &'static str = "superTabEvent";
    pub fn new(tab_index: usize, tab: impl Into<String>) -> Self {
        Self { event_type: Self::TAB_UPDATED.to_string(), tab_index, tab: tab.into(), bubbles: false, cancelable: false }
    }
    pub fn with_type(mut self, event_type: impl Into<String>) -> Self {
        self.event_type = event_type.into();
        self
    }
    pub fn clone_event(&self) -> Self {
        self.clone()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TabReorderEvent {
    pub event_type: String,
    pub from: usize,
    pub to: usize,
    pub bubbles: bool,
    pub cancelable: bool,
}

impl TabReorderEvent {
    pub const EVENT_NAME: &'static str = "tabReorder";
    pub fn new(from: usize, to: usize) -> Self {
        Self { event_type: "tabReorder".to_string(), from, to, bubbles: false, cancelable: false }
    }
    pub fn clone_event(&self) -> Self {
        self.clone()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowShadeEvent {
    pub event_type: String,
    pub opened: bool,
    pub bubbles: bool,
    pub cancelable: bool,
}

impl WindowShadeEvent {
    pub const OPENED_CHANGED: &'static str = "openedChanged";
    pub const OPEN_BEGIN: &'static str = "openBegin";
    pub const OPEN_END: &'static str = "openEnd";
    pub const CLOSE_BEGIN: &'static str = "closeBegin";
    pub const CLOSE_END: &'static str = "closeEnd";
    pub const EVENT_NAME: &'static str = "windowShadeEvent";
    pub fn new(opened: bool) -> Self {
        Self { event_type: Self::OPENED_CHANGED.to_string(), opened, bubbles: false, cancelable: false }
    }
    pub fn with_type(mut self, event_type: impl Into<String>) -> Self {
        self.event_type = event_type.into();
        self
    }
    pub fn clone_event(&self) -> Self {
        self.clone()
    }
}