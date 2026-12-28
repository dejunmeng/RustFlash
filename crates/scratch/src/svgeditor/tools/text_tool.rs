//! `TextTool.as`：文本工具。
//!
//! 点击空白处创建新的 `<text>` 元素，点击已有文本进入输入态（`is_input`、
//! 可选、带投影/辉光）；按 Enter(13)/Esc(27) 请求结束当前工具；
//! `endEdit` 中把文本写回元素并重绘，且保留怪癖：文本仍为 `" "` 时移除对象。
//! 原版依赖 Flash `TextField` 的焦点/`setSelection`/事件监听，这里用
//! `focus`、`text_buffer`、`editing` 等状态字段和显式文本更新方法模拟。

use crate::flash::{Matrix, Point};
use crate::svgutils::{ShapeProperties, SvgElement};
use crate::svgeditor::objs::{SVGTextField, SvgEditable};

#[derive(Default)]
pub struct TextTool {
    pub object: Option<SVGTextField>,
    /// 相当于 `TextField.text` 的实时文本；元素文本在 change 事件时同步。
    pub text_buffer: String,
    pub editing: bool,
    pub focus: bool,
    pub text_change_events: u32,
    pub requested_end_current_tool: bool,
    pub removed_empty: bool,
    pub glow_enabled: bool,
    pub drop_shadow: bool,
    pub is_shutting_down: bool,
}

impl TextTool {
    pub fn new() -> Self {
        Self::default()
    }

    /// 对应 `SVGEditTool` 构造时传入的 `editTag = "text"`。
    pub fn edit_tags() -> Vec<String> {
        vec!["text".to_string()]
    }

    fn create_new(&mut self, point: Point, props: &ShapeProperties) {
        let mut el = SvgElement::new("text", "");
        el.set_attribute("text-anchor", "start");
        el.text.clear();
        el.apply_shape_props(props, false);
        let mut field = SVGTextField::new(el);
        field.redraw();
        let mut m = Matrix::identity();
        m.translate(point.x, point.y);
        field.transform = m;
        self.object = Some(field);
        self.start_editing();
    }

    /// 对应 `init()`：已有对象时让舞台聚焦到它。
    pub fn init(&mut self) -> bool {
        if self.object.is_some() {
            self.focus = true;
            true
        } else {
            false
        }
    }

    fn start_editing(&mut self) {
        let Some(obj) = &mut self.object else {
            return;
        };
        obj.is_input = true;
        obj.selectable = true;
        self.editing = true;
        self.focus = true;
        self.glow_enabled = true;
        self.drop_shadow = true;
        // 刚 redraw 过的空文本字段的内容为 " "（SVGTextField.redraw 的临时值）
        self.text_buffer = if obj.element.text.is_empty() {
            " ".to_string()
        } else {
            obj.element.text.clone()
        };
        // 原版设置 type=INPUT / autoSize 后由 TextField 重新布局，这里显式重绘
        obj.redraw();
    }

    /// 对应 `edit(param1)`：
    /// - `None`：结束当前编辑并清空对象（对应 `setObject(null)`）；
    /// - 非 `text` 标签：结束编辑并清空；
    /// - `text`：结束旧编辑，开始新输入态。
    pub fn edit(&mut self, candidate: Option<SVGTextField>) -> bool {
        if candidate.is_none() {
            self.end_edit();
            self.object = None;
            self.glow_enabled = false;
            return true;
        }
        let candidate = candidate.unwrap();
        self.end_edit();
        if candidate.element.tag != "text" {
            self.object = None;
            self.glow_enabled = false;
            return true;
        }
        // 保留传入矩阵
        if candidate.transform.is_identity() {
            // 默认单位矩阵即可
        }
        self.object = Some(candidate);
        self.start_editing();
        true
    }

    /// 对应 `saveState()`：把实时文本写入元素并派发 CHANGE。
    pub fn save_state(&mut self) {
        if self.object.is_none() {
            return;
        }
        if let Some(obj) = &mut self.object {
            obj.element.text = self.text_buffer.clone();
        }
        self.text_change_events += 1;
    }

    /// 模拟 TextField 文本变化（CHANGE 事件）：更新缓冲并保存状态。
    pub fn handle_change(&mut self, new_text: String) {
        if self.object.is_none() {
            return;
        }
        self.text_buffer = new_text;
        if let Some(obj) = &mut self.object {
            obj.element.text = self.text_buffer.clone();
        }
        self.save_state();
    }

    /// 对应 `handleEvents(KeyboardEvent)`：Enter(13)/Esc(27) 取消焦点并请求
    /// 编辑器结束当前工具。返回是否命中结束键。
    pub fn handle_key(&mut self, key_code: u32) -> bool {
        if key_code == 13 || key_code == 27 {
            self.focus = false;
            self.requested_end_current_tool = true;
            true
        } else {
            false
        }
    }

    /// 对应 `endEdit()`：退出输入态、保存、重绘，文本仍为 `" "` 时移除。
    pub fn end_edit(&mut self) {
        if self.object.is_none() {
            return;
        }
        self.editing = false;
        self.glow_enabled = false;
        self.drop_shadow = false;
        self.focus = false;
        if let Some(obj) = &mut self.object {
            obj.is_input = false;
            obj.selectable = false;
        }
        self.save_state();
        if let Some(obj) = &mut self.object {
            obj.redraw();
        }
        if self.text_buffer == " " {
            self.removed_empty = true;
            self.object = None;
        }
    }

    /// 对应 `mouseDown(event)` 的 `!object` 分支：创建并进入编辑。
    pub fn mouse_down_new(&mut self, point: Point, props: &ShapeProperties) -> bool {
        if self.object.is_some() {
            return false;
        }
        self.create_new(point, props);
        true
    }

    /// 对应 `mouseDown(event)`：
    /// - 无当前对象：在 `point` 新建文本；
    /// - 已有对象：若 `hit` 就是当前对象（同 id/tag）则不处理；否则请求结束工具。
    /// 返回是否处理了按下事件。
    pub fn mouse_down(
        &mut self,
        point: Point,
        props: &ShapeProperties,
        hit: Option<&SVGTextField>,
    ) -> bool {
        if self.object.is_none() {
            self.create_new(point, props);
            return true;
        }
        let same = match (hit, &self.object) {
            (Some(h), Some(o)) => h.element.tag == o.element.tag && h.element.id == o.element.id,
            _ => false,
        };
        if !same {
            self.requested_end_current_tool = true;
        }
        false
    }

    /// 对应 `shutdown()`：退出编辑并清空焦点/对象（保留原版经 setObject(null)
    /// 间接触发 endEdit 的效果）。
    pub fn shutdown(&mut self) {
        self.end_edit();
        self.object = None;
        self.focus = false;
        self.glow_enabled = false;
        self.drop_shadow = false;
        self.is_shutting_down = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props() -> ShapeProperties {
        let mut p = ShapeProperties::default();
        p.fill_color = 0x112233;
        p.stroke_color = 0x445566;
        p.stroke_width = 2.0;
        p
    }

    #[test]
    fn new_text_input_save_and_remove_empty() {
        let mut tool = TextTool::new();
        assert_eq!(TextTool::edit_tags(), vec!["text".to_string()]);
        assert!(tool.mouse_down_new(Point::new(12.0, 34.0), &props()));
        let obj = tool.object.as_ref().unwrap();
        assert_eq!(obj.element.tag, "text");
        assert_eq!(obj.element.get_string("text-anchor", ""), "start");
        assert!((obj.transform.tx - 12.0).abs() < 1e-9);
        assert!((obj.transform.ty - 34.0).abs() < 1e-9);
        assert!(obj.is_input);
        assert!(tool.editing && tool.focus && tool.drop_shadow);
        assert_eq!(tool.text_buffer, " ");
        // 直接结束：文本还是 " " -> 移除对象并留下 removed_empty
        tool.end_edit();
        assert!(tool.removed_empty);
        assert!(tool.object.is_none());
        assert_eq!(tool.text_change_events, 1);
        assert!(!tool.drop_shadow);
    }

    #[test]
    fn existing_text_edit_enter_escape_and_shutdown() {
        let mut tool = TextTool::new();
        assert!(tool.mouse_down_new(Point::new(5.0, 6.0), &props()));
        tool.handle_change("Hello".to_string());
        assert_eq!(tool.text_change_events, 1);
        assert_eq!(tool.object.as_ref().unwrap().element.text, "Hello");
        // 构造已有文本对象进行编辑
        let mut el = SvgElement::new("text", "t1");
        el.text = "abc".to_string();
        let field = SVGTextField::new(el);
        assert!(tool.edit(Some(field)));
        assert!(tool.editing);
        assert_eq!(tool.text_buffer, "abc");
        assert!(tool.handle_key(13));
        assert!(tool.requested_end_current_tool);
        assert!(!tool.focus);
        assert!(tool.handle_key(27)); // 也返回 true
        tool.shutdown();
        assert!(tool.object.is_none());
        assert_eq!(tool.text_buffer, "abc");
        // 对象标签不是 text 时 edit 清空
        let mut bad = SvgElement::new("rect", "r1");
        bad.text = "x".to_string();
        assert!(tool.edit(Some(SVGTextField::new(bad))));
        assert!(tool.object.is_none());
    }

    #[test]
    fn mouse_down_existing_click_requests_tool_end() {
        let mut tool = TextTool::new();
        assert!(tool.mouse_down(Point::new(0.0, 0.0), &props(), None));
        assert!(tool.object.is_some());
        // 点已有对象外部：请求结束
        assert!(!tool.mouse_down(Point::new(9.0, 9.0), &props(), None));
        assert!(tool.requested_end_current_tool);
        assert_eq!(tool.init(), true);
    }
}
