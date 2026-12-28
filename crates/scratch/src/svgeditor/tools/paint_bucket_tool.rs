//! `PaintBucketTool.as`：油漆桶工具。
//!
//! 鼠标悬停在非组对象上时以 GlowFilter(2663898) 高亮，点击时把当前
//! ShapeProperties 应用到高亮对象（`applyShapeProps(..., true)`，跳过描边）
//! 并重绘。Rust 侧没有 `filters`/显示树，只保留 `highlighted_obj`、
//! `highlighted_glow` 状态和 `roll_over`/`roll_out`/`mouse_move` 数据流。

use crate::flash::Point;
use crate::svgutils::ShapeProperties;
use crate::svgeditor::objs::SvgEditable;

pub const GLOW_COLOR: u32 = 2663898;

pub struct PaintBucketTool {
    pub highlighted_obj: Option<Box<dyn SvgEditable>>,
    pub highlighted_glow: bool,
    pub over_content: bool,
    pub cursor_bm_name: Option<String>,
    pub cursor_hotspot: Option<Point>,
    pub changes: u32,
}

impl Default for PaintBucketTool {
    fn default() -> Self {
        Self::new()
    }
}

fn same_object(a: &dyn SvgEditable, b: &dyn SvgEditable) -> bool {
    let ea = a.element();
    let eb = b.element();
    ea.tag == eb.tag && ea.id == eb.id
}

impl PaintBucketTool {
    pub fn new() -> Self {
        Self {
            highlighted_obj: None,
            highlighted_glow: false,
            over_content: false,
            cursor_bm_name: Some("paintbucketOff".to_string()),
            cursor_hotspot: Some(Point::new(20.0, 18.0)),
            changes: 0,
        }
    }

    pub fn init_cursor(&self) -> Option<(String, Point)> {
        match (&self.cursor_bm_name, self.cursor_hotspot) {
            (Some(n), Some(p)) => Some((n.clone(), p)),
            _ => None,
        }
    }

    /// 对应 `edit(param1)`：忽略传入对象，把属性应用到当前高亮对象。
    pub fn edit(&mut self, props: &ShapeProperties) -> bool {
        let Some(obj) = &mut self.highlighted_obj else {
            return false;
        };
        obj.element_mut().apply_shape_props(props, true);
        obj.redraw();
        self.changes += 1;
        true
    }

    pub fn roll_over(&mut self, candidate: Option<Box<dyn SvgEditable>>) {
        self.over_content = true;
        self.check_under_mouse(candidate);
    }

    pub fn roll_out(&mut self) {
        self.over_content = false;
        self.check_under_mouse(None);
    }

    pub fn mouse_move(&mut self, candidate: Option<Box<dyn SvgEditable>>) {
        if self.over_content {
            self.check_under_mouse(candidate);
        }
    }

    /// 对应 `checkUnderMouse`：对象变化时清除旧高亮并给新对象加辉光。
    /// 返回高亮是否发生变化。
    pub fn check_under_mouse(&mut self, candidate: Option<Box<dyn SvgEditable>>) -> bool {
        let changed = match (&self.highlighted_obj, &candidate) {
            (Some(old), Some(new)) => !same_object(old.as_ref(), new.as_ref()),
            (None, None) => false,
            _ => true,
        };
        if !changed {
            return false;
        }
        self.highlighted_obj = candidate;
        self.highlighted_glow = self.highlighted_obj.is_some();
        true
    }

    pub fn shutdown(&mut self) {
        self.cursor_bm_name = None;
        self.highlighted_obj = None;
        self.highlighted_glow = false;
        self.over_content = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svgutils::SvgElement;
    use crate::svgeditor::objs::SVGShape;

    #[test]
    fn highlights_and_fills_without_touching_stroke() {
        let mut tool = PaintBucketTool::new();
        assert_eq!(tool.cursor_bm_name.as_deref(), Some("paintbucketOff"));
        assert_eq!(tool.cursor_hotspot, Some(Point::new(20.0, 18.0)));
        let mut el = SvgElement::new("path", "p1");
        el.set_attribute("fill", "#000000");
        el.set_attribute("stroke", "#0000FF");
        let shape = SVGShape::new(el);
        tool.roll_over(Some(Box::new(shape)));
        assert!(tool.highlighted_glow);
        assert!(tool.highlighted_obj.is_some());
        assert_eq!(GLOW_COLOR, 2663898);
        let mut props = ShapeProperties::default();
        props.fill_color = 0xFF0000;
        props.stroke_color = 0x00FF00;
        props.stroke_width = 5.0;
        assert!(tool.edit(&props));
        let el = tool.highlighted_obj.as_ref().unwrap().element();
        assert_eq!(el.get_string("fill", ""), "#FF0000");
        // skip_stroke=true：描边保持原值
        assert_eq!(el.get_string("stroke", ""), "#0000FF");
        assert_eq!(tool.changes, 1);
        // 同一元素（同 id）不触发高亮变化
        assert!(!tool.check_under_mouse(Some(Box::new(SVGShape::new(el.clone())))));
        assert_eq!(tool.highlighted_glow, true);
        tool.roll_out();
        assert!(tool.highlighted_obj.is_none());
        assert!(!tool.highlighted_glow);
        assert!(!tool.edit(&props));
        tool.shutdown();
        assert_eq!(tool.cursor_bm_name, None);
    }
}
