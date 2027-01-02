//! mx.controls.RichTextEditor 与 mx.controls.richTextEditorClasses.ToolBar。
//!
//! 对齐 Flex SDK `RichTextEditor.mxml` / `richTextEditorClasses/ToolBar.as`：
//! - `text`（纯文本）/`htmlText`（带格式标记）互相映射。
//! - `showControlBar`（默认 true）显示工具栏；`showToolTips`（默认 true）。
//! - `defaultLinkProtocol`（默认 `"http://"`）。
//! - 工具栏按钮：粗体/斜体/下划线（切换）、对齐（左/中/右）、项目符号、颜色。
//! - 点击工具栏区域切换对应格式并更新 `htmlText`；点击正文区不改变格式。
//! - `ToolBar`：`mx.core.Container` 的水平子类（固定 22 高度栏）。

use crate::core::{
    BuildCtx, Component, DrawOp, DrawScene, Event, EventKind, LayoutCtx, NodeId, Px, Size,
    StyleValue,
};

/// 工具栏默认高度。
pub const TOOLBAR_HEIGHT: Px = 22.0;
/// 单个工具按钮宽度。
pub const TOOL_BUTTON_WIDTH: Px = 20.0;

/// 文本对齐。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RichAlign {
    Left,
    Center,
    Right,
}

impl RichAlign {
    pub fn as_str(self) -> &'static str {
        match self {
            RichAlign::Left => "left",
            RichAlign::Center => "center",
            RichAlign::Right => "right",
        }
    }
    pub fn from_index(i: usize) -> Self {
        match i % 3 {
            1 => RichAlign::Center,
            2 => RichAlign::Right,
            _ => RichAlign::Left,
        }
    }
}

/// `mx.controls.richTextEditorClasses.ToolBar`：水平工具栏容器。
#[derive(Clone, Debug)]
pub struct ToolBar {
    pub horizontal_gap: Px,
    pub background_color: u32,
}

impl Default for ToolBar {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolBar {
    pub fn new() -> Self {
        Self {
            horizontal_gap: 7.0,
            background_color: 0xFFF0F0F0,
        }
    }
}

impl Component for ToolBar {
    fn class_name(&self) -> &'static str {
        "mx.controls.richTextEditorClasses.ToolBar"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.mouse_children = false;
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let gap = self.horizontal_gap;
        let mut x = 0.0f32;
        for c in ctx.tree.node(id).children.clone() {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout {
                continue;
            }
            x += n.actual.w.max(n.explicit_or_measured().w) + gap;
        }
        let w = if x > 0.0 { x - gap } else { 0.0 };
        Size::new(w, TOOLBAR_HEIGHT)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let mut x = 0.0f32;
        for c in ctx.tree.node(id).children.clone() {
            let cw = {
                let n = ctx.tree.node(c);
                n.actual.w.max(n.explicit_or_measured().w)
            };
            let n = ctx.tree.node_mut(c);
            n.pos = (x, 0.0);
            n.actual = Size::new(cw, h);
            x += cw + self.horizontal_gap;
        }
        let n = ctx.tree.node_mut(id);
        n.custom_draw = Some(DrawScene::new(vec![DrawOp::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
            fill: Some(self.background_color),
            border: None,
        }]));
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[derive(Clone, Debug)]
pub struct RichTextEditor {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub align: RichAlign,
    pub bullet: bool,
    pub color: u32,
    pub default_link_protocol: String,
    pub show_control_bar: bool,
    pub show_tool_tips: bool,
    pub font_size: Px,
    pub clicks: usize,
    pub changes: usize,
}

impl Default for RichTextEditor {
    fn default() -> Self {
        Self::new()
    }
}

impl RichTextEditor {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            bold: false,
            italic: false,
            underline: false,
            align: RichAlign::Left,
            bullet: false,
            color: 0xFF000000,
            default_link_protocol: "http://".to_string(),
            show_control_bar: true,
            show_tool_tips: true,
            font_size: 12.0,
            clicks: 0,
            changes: 0,
        }
    }
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    /// 由当前格式生成 `htmlText`。对齐 Flex `htmlText` 的常用标签：
    /// `<b>`/`<i>`/`<u>`/`<p align="..">`/`<li>`。
    pub fn html_text(&self) -> String {
        let mut body = self.text.clone();
        if self.underline {
            body = format!("<u>{body}</u>");
        }
        if self.italic {
            body = format!("<i>{body}</i>");
        }
        if self.bold {
            body = format!("<b>{body}</b>");
        }
        if self.bullet {
            body = format!("<ul><li>{body}</li></ul>");
        }
        if self.align != RichAlign::Left {
            body = format!("<p align=\"{}\">{body}</p>", self.align.as_str());
        }
        body
    }

    /// 由 `htmlText` 解析（简化：剥离已知标签并还原格式开关）。
    pub fn set_html_text(&mut self, html: &str) {
        let mut s = html.to_string();
        self.bold = s.contains("<b>");
        self.italic = s.contains("<i>");
        self.underline = s.contains("<u>");
        self.bullet = s.contains("<li>") || s.contains("<ul>");
        self.align = if s.contains("align=\"center\"") {
            RichAlign::Center
        } else if s.contains("align=\"right\"") {
            RichAlign::Right
        } else {
            RichAlign::Left
        };
        for tag in [
            "<b>", "</b>", "<i>", "</i>", "<u>", "</u>", "<ul>", "</ul>", "<li>", "</li>",
            "<p align=\"center\">", "<p align=\"right\">", "<p align=\"left\">", "</p>",
        ] {
            s = s.replace(tag, "");
        }
        self.text = s;
    }

    /// 工具栏按钮索引：0 bold, 1 italic, 2 underline, 3 align, 4 bullet。
    pub fn toolbar_button_at(&self, local_x: Px) -> Option<usize> {
        if local_x < 0.0 {
            return None;
        }
        let idx = (local_x / TOOL_BUTTON_WIDTH).floor() as usize;
        (idx < 5).then_some(idx)
    }

    /// 工具栏按钮矩形（供测试/绘制共用）。
    pub fn tool_button_rect(&self, index: usize) -> (Px, Px, Px, Px) {
        (index as Px * TOOL_BUTTON_WIDTH, 0.0, TOOL_BUTTON_WIDTH, TOOLBAR_HEIGHT)
    }
}

impl Component for RichTextEditor {
    fn class_name(&self) -> &'static str {
        "mx.controls.RichTextEditor"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.text.clone();
        n.button_mode = true;
        n.mouse_children = false;
        n.background_color = Some(crate::core::Color::WHITE);
        n.border_style = Some("solid".into());
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.text.clone();
        n.style_overrides.insert(
            "rich_bold".to_string(),
            StyleValue::Bool(self.bold),
        );
        n.style_overrides.insert(
            "rich_italic".to_string(),
            StyleValue::Bool(self.italic),
        );
        n.style_overrides.insert(
            "rich_underline".to_string(),
            StyleValue::Bool(self.underline),
        );
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        // Flex RichTextEditor 默认尺寸约 240x120（图文区 + 工具栏）。
        Size::new(240.0, 120.0)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let mut ops: Vec<DrawOp> = Vec::new();
        let toolbar_h = if self.show_control_bar { TOOLBAR_HEIGHT } else { 0.0 };
        if self.show_control_bar {
            ops.push(DrawOp::Rect {
                x: 0.0,
                y: 0.0,
                w,
                h: TOOLBAR_HEIGHT,
                fill: Some(0xFFF0F0F0),
                border: Some((0xFFB0B0B0, 1.0)),
            });
            // 5 个工具按钮底框 + 文本。
            let labels = ["B", "I", "U", "≡", "•"];
            let active = [self.bold, self.italic, self.underline, self.align != RichAlign::Left, self.bullet];
            for (i, (label, is_active)) in labels.iter().zip(active.iter()).enumerate() {
                let (bx, by, bw, bh) = self.tool_button_rect(i);
                if *is_active {
                    ops.push(DrawOp::Rect {
                        x: bx + 1.0,
                        y: by + 1.0,
                        w: bw - 2.0,
                        h: bh - 2.0,
                        fill: Some(0xFFCFE0F5),
                        border: Some((0xFF7FA7D9, 1.0)),
                    });
                }
                ops.push(DrawOp::Text {
                    pivot_x: 0.0,
                    pivot_y: 0.0,
                    offset_x: bx + 5.0,
                    offset_y: by + 4.0,
                    text: (*label).to_string(),
                    w: bw - 6.0,
                    h: bh - 6.0,
                    size: 11.0,
                    color: 0xFF222222,
                    angle_deg: 0.0,
                });
            }
        }
        // 正文区
        ops.push(DrawOp::Rect {
            x: 0.0,
            y: toolbar_h,
            w,
            h: (h - toolbar_h).max(0.0),
            fill: Some(0xFFFFFFFF),
            border: Some((0xFFB0B0B0, 1.0)),
        });
        let body = self.html_text();
        ops.push(DrawOp::Text {
            pivot_x: 0.0,
            pivot_y: 0.0,
            offset_x: 5.0,
            offset_y: toolbar_h + 4.0,
            text: body,
            w: (w - 10.0).max(0.0),
            h: (h - toolbar_h - 6.0).max(0.0),
            size: self.font_size,
            color: self.color,
            angle_deg: 0.0,
        });
        let n = ctx.tree.node_mut(id);
        n.custom_draw = Some(DrawScene::new(ops));
        n.text = self.text.clone();
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        if self.show_control_bar && ev.local_y < TOOLBAR_HEIGHT {
            if let Some(idx) = self.toolbar_button_at(ev.local_x) {
                match idx {
                    0 => self.bold = !self.bold,
                    1 => self.italic = !self.italic,
                    2 => self.underline = !self.underline,
                    3 => {
                        self.align = match self.align {
                            RichAlign::Left => RichAlign::Center,
                            RichAlign::Center => RichAlign::Right,
                            RichAlign::Right => RichAlign::Left,
                        }
                    }
                    4 => self.bullet = !self.bullet,
                    _ => {}
                }
                self.changes += 1;
            }
        }
        ctx.tree
            .node_mut(id)
            .dirty
            .insert(crate::core::DirtyFlags::ALL);
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;

    #[test]
    fn rich_text_editor_toggles_formatting() {
        let mut root = UiRoot::new(300.0, 200.0);
        let id = root.mount(
            Some(Box::new(RichTextEditor::new().with_text("Hello"))),
            None,
        );
        root.tree.node_mut(id).explicit = Size::new(240.0, 120.0);
        root.validate();
        // 点击 B（第 0 个按钮）。
        root.pointer_up(5.0, 5.0);
        let rte = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<RichTextEditor>())
            .unwrap();
        assert!(rte.bold);
        assert_eq!(rte.html_text(), "<b>Hello</b>");
        // 点击 I。
        root.pointer_up(25.0, 5.0);
        let rte = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<RichTextEditor>())
            .unwrap();
        assert!(rte.italic);
        assert_eq!(rte.html_text(), "<b><i>Hello</i></b>");
        // 点击对齐（第 3 个按钮）。
        root.pointer_up(65.0, 5.0);
        let rte = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<RichTextEditor>())
            .unwrap();
        assert_eq!(rte.align, RichAlign::Center);
        assert!(rte.html_text().contains("align=\"center\""));
    }

    #[test]
    fn rich_text_editor_html_roundtrip() {
        let mut rte = RichTextEditor::new().with_text("Hi");
        rte.set_html_text("<b><i><u>Hi</u></i></b>");
        assert_eq!(rte.text, "Hi");
        assert!(rte.bold && rte.italic && rte.underline);
        assert_eq!(rte.html_text(), "<b><i><u>Hi</u></i></b>");
    }

    #[test]
    fn tool_bar_measures_horizontally() {
        let mut root = UiRoot::new(300.0, 100.0);
        let tb = root.mount(Some(Box::new(ToolBar::new())), None);
        let a = root.mount(Some(Box::new(crate::mx::controls::Button::new("A"))), Some(tb));
        root.tree.node_mut(a).explicit = Size::new(20.0, 22.0);
        root.validate();
        assert_eq!(root.tree.node(a).pos, (0.0, 0.0));
        assert!(root.tree.node(tb).measured.w >= 20.0);
    }
}
