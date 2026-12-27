//! flexlib.controls.PromptingTextInput / PromptingTextArea：带 prompt 的最小输入显示。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    StyleValue, TextMeasurer,
};

/// 按 Flex 源码语义计算应显示的文本：
/// 文本为空且未聚焦时显示 prompt；密码模式把字符替换为 `*`。
pub fn prompting_display_text(
    text: &str,
    prompt: &str,
    focused: bool,
    display_as_password: bool,
) -> String {
    if text.is_empty() {
        if !prompt.is_empty() && !focused {
            prompt.to_string()
        } else {
            String::new()
        }
    } else if display_as_password {
        "*".repeat(text.chars().count())
    } else {
        text.to_string()
    }
}

pub struct PromptingTextInput {
    pub prompt: String,
    pub text: String,
    pub display_as_password: bool,
    pub focused: bool,
    pub font_size: Px,
}

impl PromptingTextInput {
    pub fn new() -> Self {
        Self {
            prompt: String::new(),
            text: String::new(),
            display_as_password: false,
            focused: false,
            font_size: 12.0,
        }
    }
    pub fn with_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.prompt = prompt.into();
        self
    }
    pub fn text_empty(&self) -> bool {
        self.text.is_empty()
    }
    pub fn displayed(&self) -> String {
        prompting_display_text(&self.text, &self.prompt, self.focused, self.display_as_password)
    }
}

impl Default for PromptingTextInput {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for PromptingTextInput {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.PromptingTextInput"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.displayed();
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let shown = self.displayed();
        ctx.tree.node_mut(id).text = shown;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let shown = self.displayed();
        let ts = SimpleFontMetrics.measure(&shown, self.font_size);
        Size::new(ts.w.max(80.0), ts.h + 4.0)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let n = ctx.tree.node_mut(id);
        n.style_overrides.insert("input_focused".into(), StyleValue::Bool(self.focused));
        n.style_overrides.insert(
            "input_prompt".into(),
            StyleValue::Bool(self.text.is_empty() && !self.focused && !self.prompt.is_empty()),
        );
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        match ev.kind {
            EventKind::FocusIn => {
                self.focused = true;
            }
            EventKind::FocusOut => {
                self.focused = false;
            }
            EventKind::Change => {
                // 文本清空标记由宿主更新 text 后同步
            }
            _ => return,
        }
        let shown = self.displayed();
        let n = ctx.tree.node_mut(id);
        n.text = shown;
        n.dirty.insert(crate::core::DirtyFlags::ALL);
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

pub struct PromptingTextArea {
    pub prompt: String,
    pub text: String,
    pub display_as_password: bool,
    pub focused: bool,
    pub font_size: Px,
    pub explicit_height_like: Option<Px>,
}

impl PromptingTextArea {
    pub fn new() -> Self {
        Self {
            prompt: String::new(),
            text: String::new(),
            display_as_password: false,
            focused: false,
            font_size: 12.0,
            explicit_height_like: None,
        }
    }
    pub fn with_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.prompt = prompt.into();
        self
    }
    pub fn displayed(&self) -> String {
        prompting_display_text(&self.text, &self.prompt, self.focused, self.display_as_password)
    }
}

impl Default for PromptingTextArea {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for PromptingTextArea {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.PromptingTextArea"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.displayed();
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let shown = self.displayed();
        ctx.tree.node_mut(id).text = shown;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let shown = self.displayed();
        let ts = SimpleFontMetrics.measure(&shown, self.font_size);
        Size::new(ts.w.max(120.0), (ts.h * 3.0).max(60.0))
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let n = ctx.tree.node_mut(id);
        n.style_overrides.insert("input_focused".into(), StyleValue::Bool(self.focused));
        n.style_overrides.insert(
            "input_prompt".into(),
            StyleValue::Bool(self.text.is_empty() && !self.focused && !self.prompt.is_empty()),
        );
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        match ev.kind {
            EventKind::FocusIn => self.focused = true,
            EventKind::FocusOut => self.focused = false,
            _ => return,
        }
        let shown = self.displayed();
        let n = ctx.tree.node_mut(id);
        n.text = shown;
        n.dirty.insert(crate::core::DirtyFlags::ALL);
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
