//! `SVGCreateTool.as`：创建类工具基类（快速/常规模式与当前位置状态）。

use crate::flash::Point;
use crate::svgeditor::objs::SvgEditable;

pub struct SVGCreateTool {
    pub new_object: Option<Box<dyn SvgEditable>>,
    pub is_quick: bool,
    pub last_pos: Option<Point>,
    pub cursor_bm_name: Option<String>,
    pub cursor_hotspot: Option<Point>,
    pub is_shutting_down: bool,
    pub cancelling: bool,
}

impl SVGCreateTool {
    pub fn new(is_quick: bool) -> Self {
        Self {
            new_object: None,
            is_quick,
            last_pos: None,
            cursor_bm_name: None,
            cursor_hotspot: None,
            is_shutting_down: false,
            cancelling: false,
        }
    }

    pub fn get_object(&self) -> Option<&dyn SvgEditable> {
        self.new_object.as_deref()
    }

    pub fn shutdown(&mut self) {
        self.is_shutting_down = true;
        self.new_object = None;
    }

    /// 对应 `cancel()`：若已创建对象则丢弃并返回 true。
    pub fn cancel(&mut self) -> bool {
        let had = self.new_object.take().is_some();
        self.cancelling = true;
        had
    }

    /// 事件分发（数据版）：`event_type` 为 `"MOUSE_DOWN"/"MOUSE_MOVE"/"MOUSE_UP"`。
    /// 具体形状创建由子类处理；此处更新 `last_pos`。
    pub fn record_event(&mut self, event_type: &str, pos: Point) {
        self.last_pos = Some(pos);
        let _ = event_type;
    }
}
