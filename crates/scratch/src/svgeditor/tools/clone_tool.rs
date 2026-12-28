//! `CloneTool.as`：克隆/复制工具。
//!
//! 原版在 `previewObjects` 中显示半透明预览，`mouseUp` 时把
//! `copiedObjects` 放到内容层并取预览位置；按住 Shift 可连续复制。
//! Rust 侧用“工具偏移 `tool_x/tool_y` + 预览对象矩阵”记录同样的数据流，
//! 不依赖 Flash 显示树。保留原版怪癖：
//! - `centerPreview()` 实际把工具位置设为“鼠标 - 预览中心”，而不是做增量；
//! - Shift 连拷只克隆 `copiedObjects`，`previewObjects` 仍是旧预览；
//! - 非 Shift 提交后 `clearCurrentClone()` 清空所有子节点与对象数组。

use crate::flash::{Matrix, Point, Rectangle};
use crate::svgeditor::objs::SvgEditable;
use crate::svgeditor::Selection;

#[derive(Default)]
pub struct CloneTool {
    pub copied_objects: Option<Vec<Box<dyn SvgEditable>>>,
    pub preview_objects: Option<Vec<Box<dyn SvgEditable>>>,
    /// 克隆前的基准矩阵（提交时只覆盖 tx/ty 为 origin + tool 位置）。
    pub origin_matrices: Vec<Matrix>,
    pub center_pt: Option<Point>,
    pub tool_x: f64,
    pub tool_y: f64,
    pub alpha: f64,
    pub cursor_bm_name: Option<String>,
    pub cursor_hotspot: Option<Point>,
    pub is_shutting_down: bool,
    pub change_events: u32,
    pub preview_children: usize,
}

impl CloneTool {
    /// 对应 `new CloneTool(editor, selection)`。
    pub fn new(selection: Option<&Selection>) -> Self {
        let mut t = Self {
            copied_objects: None,
            preview_objects: None,
            origin_matrices: Vec::new(),
            center_pt: None,
            tool_x: 0.0,
            tool_y: 0.0,
            alpha: 1.0,
            cursor_bm_name: Some("cloneOff".to_string()),
            cursor_hotspot: Some(Point::new(12.0, 21.0)),
            is_shutting_down: false,
            change_events: 0,
            preview_children: 0,
        };
        if let Some(sel) = selection {
            t.make_copies(sel);
        }
        t
    }

    pub fn init_cursor(&self) -> Option<(String, Point)> {
        match (&self.cursor_bm_name, self.cursor_hotspot) {
            (Some(n), Some(p)) => Some((n.clone(), p)),
            _ => None,
        }
    }

    /// 对应 `makeCopies(selection)`。
    pub fn make_copies(&mut self, selection: &Selection) {
        let copied = selection.clone_objs();
        let preview = selection.clone_objs();
        self.origin_matrices = copied.iter().map(|o| o.matrix()).collect();
        self.copied_objects = Some(copied);
        self.preview_objects = Some(preview);
    }

    fn bounds_of(objs: &[Box<dyn SvgEditable>]) -> Option<Rectangle> {
        let mut acc: Option<Rectangle> = None;
        for o in objs {
            let r = o.bounds_in_parent();
            acc = Some(match acc {
                None => r,
                Some(a) => a.union(&r),
            });
        }
        acc
    }

    /// 对应 `createPreview()`：计算预览中心并设置 alpha=0.5。
    pub fn create_preview(&mut self) {
        let previews = match &self.preview_objects {
            Some(p) => p,
            None => return,
        };
        self.preview_children = previews.len();
        let rect = Self::bounds_of(previews).unwrap_or_else(|| Rectangle::new(0.0, 0.0, 0.0, 0.0));
        self.center_pt = Some(Point::new(
            (rect.right() + rect.x) / 2.0,
            (rect.bottom() + rect.y) / 2.0,
        ));
        self.center_preview(Point::new(self.center_pt.unwrap().x, self.center_pt.unwrap().y));
        self.alpha = 0.5;
    }

    /// 对应 `init()`。
    pub fn init(&mut self) -> Option<(String, Point)> {
        if self.copied_objects.is_some() {
            self.create_preview();
        }
        self.init_cursor()
    }

    /// 对应 `centerPreview()`：工具位置 = 鼠标内容坐标 - 预览中心。
    pub fn center_preview(&mut self, mouse_content: Point) {
        if let Some(c) = self.center_pt {
            self.tool_x = mouse_content.x - c.x;
            self.tool_y = mouse_content.y - c.y;
        }
        // 更新预览对象的显示矩阵（基准矩阵平移 tool 偏移）
        if let Some(previews) = &mut self.preview_objects {
            for (i, obj) in previews.iter_mut().enumerate() {
                if let Some(base) = self.origin_matrices.get(i).copied() {
                    let mut m = base;
                    m.tx += self.tool_x;
                    m.ty += self.tool_y;
                    obj.set_matrix(m);
                }
            }
        }
    }

    /// 对应 `mouseMove(point)`：有复制源时把预览中心移到鼠标下。
    pub fn mouse_move(&mut self, point: Point) {
        if self.copied_objects.is_some() {
            self.center_preview(point);
        }
    }

    /// 对应 `shutdown()`：恢复层状态、清空复制缓存。
    pub fn shutdown(&mut self) {
        self.cursor_bm_name = None;
        self.is_shutting_down = true;
        self.clear_current_clone();
    }

    /// 对应 `clearCurrentClone()`。
    pub fn clear_current_clone(&mut self) {
        self.copied_objects = None;
        self.preview_objects = None;
        self.origin_matrices.clear();
        self.preview_children = 0;
        // center_pt/alpha 在原版中保留
    }

    /// 对应 `mouseUp(point, event.shiftKey)`：
    /// - 若还没有复制源，`hit_selection` 相当于鼠标下对象，建立副本并显示预览；
    /// - 否则提交 `copied_objects`（位置 = 基准 tx/ty + tool 偏移），
    ///   返回提交的对象列表，并派发 CHANGE；
    /// - Shift 时继续保留克隆源供下一次复制。
    pub fn mouse_up(
        &mut self,
        _point: Point,
        shift_key: bool,
        hit_selection: Option<&Selection>,
    ) -> Option<Vec<Box<dyn SvgEditable>>> {
        if self.copied_objects.is_none() {
            if let Some(sel) = hit_selection {
                self.make_copies(sel);
                self.create_preview();
            }
            return None;
        }
        let mut copied = self.copied_objects.take()?;
        for (i, obj) in copied.iter_mut().enumerate() {
            if let Some(base) = self.origin_matrices.get(i).copied() {
                let mut m = base;
                m.tx += self.tool_x;
                m.ty += self.tool_y;
                obj.set_matrix(m);
            }
        }
        // contentLayer.addChild + 设置预览位置已由上面的矩阵覆盖表达
        self.change_events += 1;
        if shift_key {
            self.copied_objects = Some(copied.iter().map(|o| o.clone_editable()).collect());
            // previewObjects 保持旧预览（原版怪癖）
        } else {
            self.clear_current_clone();
        }
        Some(copied)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svgutils::SvgElement;
    use crate::svgeditor::objs::SVGShape;

    fn shape(x: f64, y: f64) -> SVGShape {
        let mut el = SvgElement::new("rect", "");
        el.set_attribute("x", x);
        el.set_attribute("y", y);
        el.set_attribute("width", 10.0);
        el.set_attribute("height", 10.0);
        el.convert_to_path();
        let mut s = SVGShape::new(el);
        let mut m = Matrix::identity();
        m.translate(x, y);
        s.transform = m;
        // 元素本身在 0,0 10x10，矩阵平移
        s.element.set_attribute("x", 0.0);
        s.element.set_attribute("y", 0.0);
        s.redraw();
        s
    }

    #[test]
    fn preview_centering_and_commit_position() {
        let sel = Selection::new(vec![Box::new(shape(0.0, 0.0))]);
        let mut tool = CloneTool::new(Some(&sel));
        assert_eq!(tool.cursor_bm_name.as_deref(), Some("cloneOff"));
        assert_eq!(tool.cursor_hotspot, Some(Point::new(12.0, 21.0)));
        assert_eq!(tool.copied_objects.as_ref().unwrap().len(), 1);
        let cursor = tool.init();
        assert_eq!(cursor, Some(("cloneOff".to_string(), Point::new(12.0, 21.0))));
        assert_eq!(tool.alpha, 0.5);
        // bounds 0..10 -> center (5,5)
        assert_eq!(tool.center_pt, Some(Point::new(5.0, 5.0)));
        // 初始预览中心在 (5,5)，tool 偏移 0
        tool.mouse_move(Point::new(15.0, 25.0));
        assert!((tool.tool_x - 10.0).abs() < 1e-9);
        assert!((tool.tool_y - 20.0).abs() < 1e-9);
        assert!((tool.preview_objects.as_ref().unwrap()[0].matrix().tx - 10.0).abs() < 1e-9);
        let committed = tool.mouse_up(Point::new(15.0, 25.0), false, None).unwrap();
        assert_eq!(committed.len(), 1);
        let m = committed[0].matrix();
        assert!((m.tx - 10.0).abs() < 1e-9);
        assert!((m.ty - 20.0).abs() < 1e-9);
        assert_eq!(tool.change_events, 1);
        assert!(tool.copied_objects.is_none());
        assert!(tool.preview_objects.is_none());
        assert_eq!(tool.preview_children, 0);
    }

    #[test]
    fn first_click_creates_preview_and_shift_keeps_source() {
        let mut tool = CloneTool::new(None);
        assert!(tool.copied_objects.is_none());
        let sel = Selection::new(vec![Box::new(shape(0.0, 0.0))]);
        assert!(tool.mouse_up(Point::new(0.0, 0.0), false, Some(&sel)).is_none());
        assert_eq!(tool.copied_objects.as_ref().unwrap().len(), 1);
        assert_eq!(tool.alpha, 0.5);
        // Shift 连续复制：提交后仍保留 copiedObjects/preview
        tool.mouse_move(Point::new(100.0, 100.0));
        let first = tool.mouse_up(Point::new(100.0, 100.0), true, None).unwrap();
        assert!((first[0].matrix().tx - 95.0).abs() < 1e-9);
        assert!(tool.copied_objects.is_some());
        assert!(tool.preview_objects.is_some());
        // 再移动并再次 Shift 复制，新提交仍取预览位置
        tool.mouse_move(Point::new(200.0, 50.0));
        let second = tool.mouse_up(Point::new(200.0, 50.0), true, None).unwrap();
        assert!((second[0].matrix().tx - 195.0).abs() < 1e-9);
        assert!((second[0].matrix().ty - 45.0).abs() < 1e-9);
        assert_eq!(tool.change_events, 2);
        // shutdown 清空
        tool.shutdown();
        assert!(tool.copied_objects.is_none());
        assert!(tool.preview_objects.is_none());
        assert!(tool.is_shutting_down);
        assert_eq!(tool.cursor_bm_name, None);
    }
}
