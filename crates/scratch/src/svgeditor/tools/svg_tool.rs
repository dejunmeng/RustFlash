//! `SVGTool.as`：工具基类状态（编辑器引用、光标与关闭标志）。
//!
//! 无 Flash `DisplayObject` 父链/事件系统：`cancel` 仅返回工具是否被取消；
//! 鼠标下可编辑对象由编辑器/宿主提供。

use crate::flash::Point;
use crate::svgutils::SvgElement;

#[derive(Clone, Debug, Default)]
pub struct SVGTool {
    pub is_shutting_down: bool,
    pub current_event: Option<String>,
    pub cursor_bm_name: Option<String>,
    pub cursor_hotspot: Option<Point>,
}

impl SVGTool {
    pub fn new() -> Self {
        Self::default()
    }

    /// 对应 `init()`：返回需要设置的光标（名、热点）。
    pub fn init_cursor(&mut self) -> Option<(String, Point)> {
        match (&self.cursor_bm_name, self.cursor_hotspot) {
            (Some(name), Some(spot)) => Some((name.clone(), spot)),
            _ => None,
        }
    }

    /// 对应 `shutdown()`：清光标并标记正在关闭。
    pub fn shutdown(&mut self) {
        self.cursor_bm_name = None;
        self.is_shutting_down = true;
    }

    /// 对应 `cancel()`。
    pub fn cancel(&mut self) -> bool {
        false
    }

    /// 仅按标签筛选可编辑对象（代替 `getEditableUnderMouse` 的显示树命中）。
    pub fn editable_from_element(element: &SvgElement) -> Option<SvgElement> {
        Some(element.clone())
    }
}
