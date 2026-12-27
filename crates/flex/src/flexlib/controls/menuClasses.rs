//! flexlib.controls.menuClasses.VerticalMenuItemRenderer：垂直菜单项渲染器。
//!
//! Legacy 仅继承 `mx.controls.menuClasses.MenuItemRenderer`，唯一逻辑是
//! `updateDisplayList` 中把分支图标（`branchIcon`）翻转并右移：
//! `scaleX = -1` 后 (0,0) 变为图标右上角，因此 `x = leftMargin + width`（默认边距 5）。
//! Rust 侧 `TreeNode` 无 scale 字段，翻转状态保留在结构体中供宿主绘制。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

pub const DEFAULT_LEFT_MARGIN: Px = 5.0;
pub const DEFAULT_ITEM_HEIGHT: Px = 22.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BranchIconState {
    pub width: Px,
    pub height: Px,
    /// 翻转后恒为 -1（Legacy `updateDisplayList` 实设）。
    pub scale_x: f32,
    /// 翻转后 `x = leftMargin + width`。
    pub x: Px,
    pub y: Px,
}

impl BranchIconState {
    pub fn flipped(left_margin: Px, width: Px, height: Px) -> Self {
        Self { width, height, scale_x: -1.0, x: left_margin + width, y: 0.0 }
    }
}

pub struct VerticalMenuItemRenderer {
    pub text: String,
    pub left_margin: Px,
    pub item_height: Px,
    pub branch_icon: Option<BranchIconState>,
    pub selected: bool,
    pub clicks: usize,
}

impl VerticalMenuItemRenderer {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            left_margin: DEFAULT_LEFT_MARGIN,
            item_height: DEFAULT_ITEM_HEIGHT,
            branch_icon: None,
            selected: false,
            clicks: 0,
        }
    }

    /// 设置分支图标尺寸并按 Legacy 规则翻转/定位。
    pub fn with_branch_icon(mut self, width: Px, height: Px) -> Self {
        self.branch_icon = Some(BranchIconState::flipped(self.left_margin, width, height));
        self
    }

    /// `updateDisplayList`：有分支图标时重新应用翻转定位（`leftMargin` 变更后调用）。
    pub fn update_display_list(&mut self) {
        if let Some(icon) = &mut self.branch_icon {
            icon.scale_x = -1.0;
            icon.x = self.left_margin + icon.width;
        }
    }

    pub fn measured_size(&self) -> Size {
        let mut w = SimpleFontMetrics.measure(&self.text, 12.0).w + self.left_margin * 2.0;
        if let Some(icon) = &self.branch_icon {
            w = w.max(icon.x + icon.width);
        }
        Size::new(w.max(20.0), self.item_height)
    }
}

impl Default for VerticalMenuItemRenderer {
    fn default() -> Self {
        Self::new("")
    }
}

impl Component for VerticalMenuItemRenderer {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.menuClasses.VerticalMenuItemRenderer"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.text.clone();
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.text.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn update_display_list(&mut self, _id: NodeId, _ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        // 保持与 Legacy 同名的钩子：仅重算分支图标翻转定位。
        VerticalMenuItemRenderer::update_display_list(self);
    }
    fn on_event(&mut self, _id: NodeId, _ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            self.selected = !self.selected;
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}