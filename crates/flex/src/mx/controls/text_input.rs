//! mx.controls.TextInput / TextArea: minimal editable-looking text controls.

use crate::core::{BuildCtx, Component, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size, StyleValue, TextMeasurer};

pub struct TextInput {
    pub text: String,
    pub prompt: String,
    pub multiline: bool,
    pub font_size: Px,
    /// 键盘焦点（由 iced Program 的输入焦点同步写入）。
    pub focused: bool,
}

impl TextInput {
    pub fn new(multiline: bool) -> Self {
        Self { text: String::new(), prompt: String::new(), multiline, font_size: 12.0, focused: false }
    }
    fn shown(&self) -> &str {
        if self.text.is_empty() { &self.prompt } else { &self.text }
    }
    pub fn is_showing_prompt(&self) -> bool {
        self.text.is_empty() && !self.prompt.is_empty()
    }
}

impl Component for TextInput {
    fn class_name(&self) -> &'static str {
        if self.multiline { "mx.controls.TextArea" } else { "mx.controls.TextInput" }
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.shown().to_string();
        n.background_color = Some(crate::core::Color::WHITE);
        n.border_style = Some("solid".into());
        n.background_alpha = 1.0;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.shown().to_string();
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let n = ctx.tree.node_mut(id);
        n.style_overrides.insert("input_focused".into(), StyleValue::Bool(self.focused));
        n.style_overrides.insert("input_prompt".into(), StyleValue::Bool(self.is_showing_prompt()));
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let m = SimpleFontMetrics.measure(self.shown(), self.font_size);
        let (pad_x, pad_y) = (8.0, 4.0);
        if self.multiline {
            Size::new((m.w + pad_x * 2.0).max(120.0), (m.h + pad_y * 2.0).max(48.0))
        } else {
            Size::new((m.w + pad_x * 2.0).max(60.0), m.h + pad_y * 2.0)
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}
