//! flexlib.mdi.containers：MDI 容器占位类型，并重导出既有 MDIWindow/MDICanvas。

use crate::core::{BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size};

pub use crate::flexlib::containers::mdi::{
    MDICanvas, MDIWindow, MDIWindowHit, WINDOW_CONTROLS_WIDTH, WINDOW_TITLE_HEIGHT,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MDIWindowState {
    pub maximized: bool,
    pub minimized: bool,
}

impl MDIWindowState {
    pub const NORMAL: i32 = 0;
    pub const MINIMIZED: i32 = 1;
    pub const MAXIMIZED: i32 = 2;

    pub fn new(maximized: bool, minimized: bool) -> Self {
        Self { maximized, minimized }
    }

    pub fn from_state(state: i32) -> Self {
        Self { maximized: state == Self::MAXIMIZED, minimized: state == Self::MINIMIZED }
    }

    pub fn to_state(&self) -> i32 {
        if self.minimized {
            Self::MINIMIZED
        } else if self.maximized {
            Self::MAXIMIZED
        } else {
            Self::NORMAL
        }
    }
}

/// 最小窗口缩放手柄（Component 8x8）。
///
/// 同时提供与 Legacy `flexlib.mdi.containers.MDIResizeHandle` 对应的 8 个
/// 手柄名称常量与方向判断函数，供拖动/缩放与吸附逻辑共用。
pub struct MDIResizeHandle {
    pub clicks: usize,
}

impl MDIResizeHandle {
    pub const LEFT: &'static str = "left";
    pub const RIGHT: &'static str = "right";
    pub const TOP: &'static str = "top";
    pub const BOTTOM: &'static str = "bottom";
    pub const TOP_LEFT: &'static str = "topLeft";
    pub const TOP_RIGHT: &'static str = "topRight";
    pub const BOTTOM_LEFT: &'static str = "bottomLeft";
    pub const BOTTOM_RIGHT: &'static str = "bottomRight";

    pub fn is_top(handle: &str) -> bool {
        handle == Self::TOP || handle == Self::TOP_LEFT || handle == Self::TOP_RIGHT
    }
    pub fn is_bottom(handle: &str) -> bool {
        handle == Self::BOTTOM || handle == Self::BOTTOM_LEFT || handle == Self::BOTTOM_RIGHT
    }
    pub fn is_left(handle: &str) -> bool {
        handle == Self::LEFT || handle == Self::TOP_LEFT || handle == Self::BOTTOM_LEFT
    }
    pub fn is_right(handle: &str) -> bool {
        handle == Self::RIGHT || handle == Self::TOP_RIGHT || handle == Self::BOTTOM_RIGHT
    }

    pub fn new() -> Self {
        Self { clicks: 0 }
    }
    pub fn measured_size(&self) -> Size {
        Size::new(8.0, 8.0)
    }
}

impl Default for MDIResizeHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for MDIResizeHandle {
    fn class_name(&self) -> &'static str {
        "flexlib.mdi.containers.MDIResizeHandle"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// 最小窗口控制按钮容器（对应 Legacy `MDIWindowControlsContainer`）。
pub struct MDIWindowControlsContainer {
    pub buttons: Vec<String>,
    pub clicks: usize,
    pub button_size: Px,
    /// 所属窗口标题（Legacy `window` 引用）。
    pub window_title: Option<String>,
    pub minimize_btn: bool,
    pub maximize_restore_btn: bool,
    pub close_btn: bool,
}

impl MDIWindowControlsContainer {
    pub fn new() -> Self {
        Self {
            buttons: Vec::new(),
            clicks: 0,
            button_size: 16.0,
            window_title: None,
            minimize_btn: true,
            maximize_restore_btn: true,
            close_btn: true,
        }
    }

    pub fn with_window(mut self, title: impl Into<String>) -> Self {
        self.window_title = Some(title.into());
        self
    }

    /// 按窗口 `showControls` / `showCloseButton` 计算可见按钮名。
    pub fn visible_buttons(&self, show_controls: bool, show_close_button: bool) -> Vec<&'static str> {
        if !show_controls {
            return Vec::new();
        }
        let mut out = Vec::new();
        if self.minimize_btn {
            out.push("minimize");
        }
        if self.maximize_restore_btn {
            out.push("maximizeRestore");
        }
        if self.close_btn && show_close_button {
            out.push("close");
        }
        out
    }
    pub fn with_buttons(mut self, buttons: Vec<String>) -> Self {
        self.buttons = buttons;
        self
    }
    pub fn measured_size(&self) -> Size {
        let n = self.buttons.len().max(1) as Px;
        Size::new(n * self.button_size, self.button_size)
    }
}

impl Default for MDIWindowControlsContainer {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for MDIWindowControlsContainer {
    fn class_name(&self) -> &'static str {
        "flexlib.mdi.containers.MDIWindowControlsContainer"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
        for (i, label) in self.buttons.iter().enumerate() {
            let child = ctx.tree.add_node("mx.controls.Button");
            let cn = ctx.tree.node_mut(child);
            cn.text = label.clone();
            cn.pos = (i as Px * self.button_size, 0.0);
            cn.explicit = Size::new(self.button_size, self.button_size);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.button_mode = true;
            cn.mouse_children = false;
            cn.tab_enabled = false;
            ctx.tree.add_child(id, child);
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, h: Px) {
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let n = ctx.tree.node_mut(c);
            n.pos = (i as Px * self.button_size, 0.0);
            n.actual = Size::new(self.button_size, h.max(self.button_size));
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
