//! `SVGTextField.as`：SVG 文本对象的可编辑包装。
//!
//! 原版继承 `TextField`，`redraw()` 中把空文本临时设为 `" "` 再调用
//! `renderTextOn(this)`；同时有一个怪癖：`type == INPUT` 且文本长度 < 4 时
//! 宽度额外加 25（这里仅在 `width` 字段上记录）。

use crate::flash::{Matrix, Rectangle};
use crate::svgutils::{SvgElement, SvgTextDraw};
use super::SvgEditable;

#[derive(Clone, Debug)]
pub struct SVGTextField {
    pub element: SvgElement,
    pub transform: Matrix,
    pub text_draw: Option<SvgTextDraw>,
    /// 原版 `TextField.type == TextFieldType.INPUT`（默认 DYNAMIC）。
    pub is_input: bool,
    pub selectable: bool,
    pub width: f64,
    pub height: f64,
}

impl SVGTextField {
    pub fn new(element: SvgElement) -> Self {
        let mut element = element;
        if element.text.is_empty() && !element.attributes.contains_key("text") {
            // 原版 `if (this.element.text == null) this.element.text = "";`
            element.text.clear();
        }
        Self {
            element,
            transform: Matrix::identity(),
            text_draw: None,
            is_input: false,
            selectable: true,
            width: 0.0,
            height: 0.0,
        }
    }

    pub fn clone_obj(&self) -> SVGTextField {
        let mut c = SVGTextField::new(self.element.clone_element());
        c.transform = self.transform;
        c.is_input = self.is_input;
        c.selectable = self.selectable;
        c.redraw();
        c
    }
}

impl SvgEditable for SVGTextField {
    fn get_element(&mut self) -> SvgElement {
        self.element.transform = Some(self.transform);
        self.element.clone_element()
    }

    fn redraw(&mut self) {
        // 原版：type==INPUT 且文本长度 < 4 时重绘后 width += 25
        let short_input = self.is_input && self.element.text.chars().count() < 4;
        let saved_text = self.element.text.clone();
        if self.element.text.is_empty() {
            self.element.text = " ".to_string();
        }
        let draw = self.element.render_text_on();
        self.element.text = saved_text;
        if let Some(d) = &draw {
            self.width = d.width;
            self.height = d.height;
        }
        self.text_draw = draw;
        if short_input {
            self.width += 25.0;
        }
    }

    fn clone_editable(&self) -> Box<dyn SvgEditable> {
        Box::new(self.clone_obj())
    }

    fn matrix(&self) -> Matrix {
        self.transform
    }
    fn set_matrix(&mut self, m: Matrix) {
        self.transform = m;
    }
    fn element(&self) -> &SvgElement {
        &self.element
    }
    fn element_mut(&mut self) -> &mut SvgElement {
        &mut self.element
    }
    fn local_bounds(&self) -> Rectangle {
        if let Some(d) = &self.text_draw {
            Rectangle::new(d.x, d.y, d.width, d.height)
        } else {
            Rectangle::new(0.0, 0.0, self.width, self.height)
        }
    }
    fn is_text_field(&self) -> bool {
        true
    }
    fn can_move_by_mouse(&self) -> bool {
        !self.is_input
    }
}
