//! `EyeDropperTool.as`：吸管工具。
//!
//! 原版只有两步：构造时设置光标 `eyedropperOff` 与热点 `(14, 20)`；
//! 点击可编辑对象时调用 `editor.updateShapeUI(param1)` 拾取填充/描边样式。
//! 由于没有 `SVGEdit` 显示层，本移植直接记录最近一次被拾取的对象与
//! 元素快照（`picked_element`），并统计 `update_ui_calls`。

use crate::flash::Point;
use crate::svgutils::SvgElement;
use crate::svgeditor::objs::SvgEditable;
use crate::svgeditor::tools::SVGEditTool;

#[derive(Default)]
pub struct EyeDropperTool {
    pub base: SVGEditTool,
    pub picked_element: Option<SvgElement>,
    pub update_ui_calls: u32,
    pub cursor_bm_name: Option<String>,
    pub cursor_hotspot: Option<Point>,
}

impl EyeDropperTool {
    pub fn new() -> Self {
        Self {
            base: SVGEditTool::new(None),
            picked_element: None,
            update_ui_calls: 0,
            cursor_bm_name: Some("eyedropperOff".to_string()),
            cursor_hotspot: Some(Point::new(14.0, 20.0)),
        }
    }

    pub fn init_cursor(&self) -> Option<(String, Point)> {
        match (&self.cursor_bm_name, self.cursor_hotspot) {
            (Some(n), Some(p)) => Some((n.clone(), p)),
            _ => None,
        }
    }

    /// 对应 `edit(param1)`：不把对象设为编辑对象，只更新形状 UI。
    /// 返回被拾取的元素快照（无对象时为 None）。
    pub fn edit(&mut self, candidate: Option<Box<dyn SvgEditable>>) -> Option<SvgElement> {
        self.update_ui_calls += 1;
        match candidate {
            Some(mut obj) => {
                let el = obj.get_element();
                self.picked_element = Some(el.clone());
                self.base.object = Some(obj);
                Some(el)
            }
            None => {
                self.picked_element = None;
                self.base.object = None;
                None
            }
        }
    }

    pub fn shutdown(&mut self) {
        self.cursor_bm_name = None;
        self.base.shutdown();
        self.picked_element = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svgutils::SvgElement;
    use crate::svgeditor::objs::SVGShape;

    #[test]
    fn picks_shape_and_returns_its_element() {
        let mut tool = EyeDropperTool::new();
        assert_eq!(tool.cursor_bm_name.as_deref(), Some("eyedropperOff"));
        assert_eq!(tool.cursor_hotspot, Some(Point::new(14.0, 20.0)));
        let el = SvgElement::new("rect", "r1");
        let shape = SVGShape::new(el.clone());
        let picked = tool.edit(Some(Box::new(shape))).unwrap();
        assert_eq!(picked.tag, "rect");
        assert_eq!(tool.update_ui_calls, 1);
        assert_eq!(tool.picked_element.as_ref().unwrap().id, "r1");
        assert!(tool.base.get_object().is_some());
        assert!(tool.edit(None).is_none());
        assert_eq!(tool.update_ui_calls, 2);
        assert!(tool.picked_element.is_none());
        tool.shutdown();
        assert!(tool.cursor_bm_name.is_none());
        assert!(tool.base.get_object().is_none());
    }
}
