//! flexlib.containers.{MDIWindow, MDICanvas}：MDI 窗口与桌面容器。
//!
//! `MDIWindow` 提供与 Legacy `flexlib.mdi.containers.MDIWindow` 对齐的几何、
//! 命中测试（标题栏 / 最小化 / 最大化还原 / 关闭按钮 / 8 个缩放手柄）、拖动、
//! 缩放、最小化/最大化/还原状态切换；`MDICanvas` 是桌面背景容器，既可管理
//! `windows` 列表生成的内部窗口节点，也可配合 iced `custom_with` 挂载真实
//! [`MDIWindow`] 子组件。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    StyleValue, TextMeasurer,
};
use crate::flexlib::mdi::containers::MDIResizeHandle;

/// 标题栏高度（与皮肤绘制一致）。
pub const WINDOW_TITLE_HEIGHT: Px = 20.0;
/// 标题栏右侧三个按钮的默认占位宽度。
pub const WINDOW_CONTROLS_WIDTH: Px = 52.0;

/// 窗口局部坐标（相对窗口左上角）的命中区域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MDIWindowHit {
    /// 不在窗口范围内。
    Outside,
    /// 客户区（窗口内容区域）。
    Client,
    /// 标题栏空白区域（可拖动、双击最大化/还原）。
    TitleBar,
    MinimizeButton,
    MaximizeButton,
    CloseButton,
    /// 8 个缩放手柄之一，取值为 [`MDIResizeHandle`] 常量。
    Resize(&'static str),
}

#[derive(Clone, Debug)]
pub struct MDIWindow {
    pub title: String,
    pub x: Px,
    pub y: Px,
    pub width: Px,
    pub height: Px,
    pub clicks: usize,
    pub dragging: bool,
    pub resizing: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub has_focus: bool,
    pub resizable: bool,
    pub draggable: bool,
    pub saved_rect: Option<(Px, Px, Px, Px)>,
    /// 最小尺寸（对应 Legacy `UIComponent.minWidth/minHeight`，默认 200）。
    pub min_width: Px,
    pub min_height: Px,
    /// 边缘 / 角落缩放手柄的响应尺寸。
    pub edge_handle_size: Px,
    pub corner_handle_size: Px,
    /// 从最大化状态最小化时记录，用于还原回最大化。
    pub prev_maximized: bool,
    /// 是否显示标题栏控制按钮（最小化后会隐藏）。
    pub show_controls: bool,
    /// 是否显示关闭按钮（Legacy `showCloseButton`）。
    pub show_close_button: bool,
    /// 是否已关闭（Legacy `close()` 派发 CLOSE 事件）。
    pub closed: bool,
    /// `saveStyle()` 保存的背景透明度（Legacy 的 backgroundAlphaRestore）。
    pub background_alpha_saved: Option<f32>,
    /// 是否已调用 `saveStyle()`。
    pub style_saved: bool,
}

impl MDIWindow {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 150.0,
            clicks: 0,
            dragging: false,
            resizing: false,
            minimized: false,
            maximized: false,
            has_focus: false,
            resizable: true,
            draggable: true,
            saved_rect: None,
            min_width: 200.0,
            min_height: 200.0,
            edge_handle_size: 4.0,
            corner_handle_size: 10.0,
            prev_maximized: false,
            show_controls: true,
            show_close_button: true,
            closed: false,
            background_alpha_saved: None,
            style_saved: false,
        }
    }

    pub const CONTEXT_MENU_LABEL_MINIMIZE: &'static str = "Minimize";
    pub const CONTEXT_MENU_LABEL_MAXIMIZE: &'static str = "Maximize";
    pub const CONTEXT_MENU_LABEL_RESTORE: &'static str = "Restore";
    pub const CONTEXT_MENU_LABEL_CLOSE: &'static str = "Close";

    /// 对应 Legacy `saveStyle()`：记录背景透明度供还原。
    pub fn save_style(&mut self, background_alpha: f32) {
        self.background_alpha_saved = Some(background_alpha);
        self.style_saved = true;
    }

    /// 对应 Legacy `restoreStyle()`：清空已保存的样式。
    pub fn restore_style(&mut self) -> Option<f32> {
        self.style_saved = false;
        self.background_alpha_saved.take()
    }

    /// 对应 Legacy `getTitleTextField()` 的文本内容。
    pub fn get_title_text_field(&self) -> String {
        self.title.clone()
    }

    /// 对应 Legacy `getTitleIconObject()`：无图标时返回 `None`。
    pub fn get_title_icon_object(&self) -> Option<String> {
        None
    }

    /// 关闭窗口（Legacy `close()`：派发 CLOSE 事件）。
    pub fn close(&mut self) {
        self.closed = true;
        self.dragging = false;
        self.resizing = false;
    }

    /// Legacy `updateContextMenu()` 别名（状态变化时刷新）。
    pub fn update_context_menu(&self) -> Vec<(&'static str, bool)> {
        self.context_menu_items()
    }

    /// 对应 Legacy `updateContextMenu()`：按状态返回启用的上下文菜单项。
    pub fn context_menu_items(&self) -> Vec<(&'static str, bool)> {
        vec![
            (Self::CONTEXT_MENU_LABEL_MINIMIZE, !self.minimized),
            (Self::CONTEXT_MENU_LABEL_MAXIMIZE, !self.maximized),
            (Self::CONTEXT_MENU_LABEL_RESTORE, self.minimized || self.maximized),
            (Self::CONTEXT_MENU_LABEL_CLOSE, true),
        ]
    }

    /// Legacy `savedWindowRect` 的别名访问。
    pub fn saved_window_rect(&self) -> Option<(Px, Px, Px, Px)> {
        self.saved_rect
    }

    /// Legacy `windowState` 枚举值（NORMAL=0 / MINIMIZED=1 / MAXIMIZED=2）。
    pub fn window_state(&self) -> i32 {
        if self.minimized {
            1
        } else if self.maximized {
            2
        } else {
            0
        }
    }

    /// Legacy `unMinimize` 的别名（容器尺寸未知时恢复保存的矩形）。
    pub fn un_minimize_alias(&mut self) {
        self.un_minimize()
    }

    /// 设置窗口矩形并返回自身（链式初始化）。
    pub fn with_rect(mut self, x: Px, y: Px, width: Px, height: Px) -> Self {
        self.x = x;
        self.y = y;
        self.width = width;
        self.height = height;
        self
    }

    /// 初始化时保留最小尺寸不超过当前尺寸，避免小窗口无法拖动/缩放。
    pub fn fit_min_size(mut self) -> Self {
        self.min_width = self.min_width.min(self.width.max(40.0));
        self.min_height = self.min_height.min(self.height.max(WINDOW_TITLE_HEIGHT));
        self
    }

    pub fn rect(&self) -> (Px, Px, Px, Px) {
        (self.x, self.y, self.width, self.height)
    }

    pub fn right(&self) -> Px {
        self.x + self.width
    }

    pub fn bottom(&self) -> Px {
        self.y + self.height
    }

    /// 命中测试：输入为相对窗口左上角的局部坐标。
    ///
    /// 优先级与 Legacy 叠加顺序一致：标题栏按钮 > 缩放手柄 > 标题栏 > 客户区。
    /// 最小化时只响应标题栏（点击标题栏还原）。
    pub fn hit_test(&self, lx: Px, ly: Px) -> MDIWindowHit {
        if lx < 0.0 || ly < 0.0 || lx >= self.width || ly >= self.height {
            return MDIWindowHit::Outside;
        }
        let th = WINDOW_TITLE_HEIGHT.min(self.height);
        if self.minimized {
            return if ly <= th {
                MDIWindowHit::TitleBar
            } else {
                MDIWindowHit::Outside
            };
        }
        // 标题栏右侧按钮（与皮肤绘制位置对应）。
        if self.show_controls && ly <= th && self.width > 58.0 && th >= 14.0 {
            if lx >= self.width - 25.0 {
                return MDIWindowHit::CloseButton;
            }
            if lx >= self.width - 39.0 {
                return MDIWindowHit::MaximizeButton;
            }
            if lx >= self.width - 52.0 {
                return MDIWindowHit::MinimizeButton;
            }
        }
        // 缩放手柄（最大化时禁用）。
        if self.resizable && !self.maximized {
            let e = self.edge_handle_size;
            let c = self.corner_handle_size;
            let near_l = lx <= e;
            let near_r = lx >= self.width - e;
            let near_t = ly <= e;
            let near_b = ly >= self.height - e;
            let corner_l = lx <= c;
            let corner_r = lx >= self.width - c;
            let corner_t = ly <= c;
            let corner_b = ly >= self.height - c;
            if corner_l && corner_t {
                return MDIWindowHit::Resize(MDIResizeHandle::TOP_LEFT);
            }
            if corner_r && corner_t {
                return MDIWindowHit::Resize(MDIResizeHandle::TOP_RIGHT);
            }
            if corner_r && corner_b {
                return MDIWindowHit::Resize(MDIResizeHandle::BOTTOM_RIGHT);
            }
            if corner_l && corner_b {
                return MDIWindowHit::Resize(MDIResizeHandle::BOTTOM_LEFT);
            }
            if near_t {
                return MDIWindowHit::Resize(MDIResizeHandle::TOP);
            }
            if near_b {
                return MDIWindowHit::Resize(MDIResizeHandle::BOTTOM);
            }
            if near_l {
                return MDIWindowHit::Resize(MDIResizeHandle::LEFT);
            }
            if near_r {
                return MDIWindowHit::Resize(MDIResizeHandle::RIGHT);
            }
        }
        if ly <= th {
            MDIWindowHit::TitleBar
        } else {
            MDIWindowHit::Client
        }
    }

    /// 拖动简化：按增量更新位置并标记 dragging。
    pub fn drag_by(&mut self, dx: Px, dy: Px) {
        self.x += dx;
        self.y += dy;
        self.dragging = true;
    }

    /// 标题栏拖动：`grab_dx/grab_dy` 为按下点相对窗口左上角的偏移。
    /// 开启边界约束时把窗口夹在容器内（对应 Legacy `enforceBoundaries`）。
    pub fn drag_to(
        &mut self,
        pointer_x: Px,
        pointer_y: Px,
        grab_dx: Px,
        grab_dy: Px,
        container_w: Px,
        container_h: Px,
        enforce_boundaries: bool,
    ) {
        let mut nx = pointer_x - grab_dx;
        let mut ny = pointer_y - grab_dy;
        if enforce_boundaries {
            nx = nx.max(0.0).min((container_w - self.width).max(0.0));
            ny = ny.max(0.0).min((container_h - self.height).max(0.0));
        }
        self.x = nx;
        self.y = ny;
        self.dragging = true;
    }

    pub fn end_drag(&mut self) {
        self.dragging = false;
    }

    /// 对应 Legacy `updateWindowSize`：根据缩放手柄与起始矩形计算新矩形。
    ///
    /// `orig` 为按下时的 `(x, y, width, height)`，`dx/dy` 为鼠标相对按下点的位移；
    /// 指针必须在容器内才更新对应边，并强制 `min_width/min_height`。
    #[allow(clippy::too_many_arguments)]
    pub fn resize_from(
        &mut self,
        handle: &str,
        orig: (Px, Px, Px, Px),
        dx: Px,
        dy: Px,
        pointer_x: Px,
        pointer_y: Px,
        container_w: Px,
        container_h: Px,
    ) {
        let (sx, sy, sw, sh) = orig;
        let max_x = sx + (sw - self.min_width);
        let max_y = sy + (sh - self.min_height);
        self.resizing = true;
        match handle {
            MDIResizeHandle::TOP => {
                if pointer_y > 0.0 {
                    self.y = (sy + dy).min(max_y);
                    self.height = (sh - dy).max(self.min_height);
                }
            }
            MDIResizeHandle::RIGHT => {
                if pointer_x < container_w {
                    self.width = (sw + dx).max(self.min_width);
                }
            }
            MDIResizeHandle::BOTTOM => {
                if pointer_y < container_h {
                    self.height = (sh + dy).max(self.min_height);
                }
            }
            MDIResizeHandle::LEFT => {
                if pointer_x > 0.0 {
                    self.x = (sx + dx).min(max_x);
                    self.width = (sw - dx).max(self.min_width);
                }
            }
            MDIResizeHandle::TOP_LEFT => {
                if pointer_x > 0.0 && pointer_y > 0.0 {
                    self.x = (sx + dx).min(max_x);
                    self.y = (sy + dy).min(max_y);
                    self.width = (sw - dx).max(self.min_width);
                    self.height = (sh - dy).max(self.min_height);
                }
            }
            MDIResizeHandle::TOP_RIGHT => {
                if pointer_x < container_w && pointer_y > 0.0 {
                    self.y = (sy + dy).min(max_y);
                    self.width = (sw + dx).max(self.min_width);
                    self.height = (sh - dy).max(self.min_height);
                }
            }
            MDIResizeHandle::BOTTOM_RIGHT => {
                if pointer_x < container_w && pointer_y < container_h {
                    self.width = (sw + dx).max(self.min_width);
                    self.height = (sh + dy).max(self.min_height);
                }
            }
            MDIResizeHandle::BOTTOM_LEFT => {
                if pointer_x > 0.0 && pointer_y < container_h {
                    self.x = (sx + dx).min(max_x);
                    self.width = (sw - dx).max(self.min_width);
                    self.height = (sh + dy).max(self.min_height);
                }
            }
            _ => {}
        }
    }

    pub fn minimize(&mut self) {
        if self.minimized {
            return;
        }
        self.prev_maximized = self.maximized;
        if !self.maximized && self.saved_rect.is_none() {
            self.saved_rect = Some((self.x, self.y, self.width, self.height));
        }
        self.minimized = true;
        self.maximized = false;
        self.dragging = false;
        self.resizing = false;
        self.show_controls = false;
    }

    /// 从最小化恢复；若最小化前是最大化状态则恢复为最大化。
    pub fn un_minimize_in(&mut self, container_w: Px, container_h: Px) {
        if !self.minimized {
            return;
        }
        let was_max = self.prev_maximized;
        self.minimized = false;
        self.show_controls = true;
        self.prev_maximized = false;
        if was_max {
            self.maximize(container_w, container_h);
        } else {
            self.restore();
        }
    }

    pub fn un_minimize(&mut self) {
        if !self.minimized {
            return;
        }
        self.minimized = false;
        self.show_controls = true;
        if let Some((x, y, w, h)) = self.saved_rect.take() {
            self.x = x;
            self.y = y;
            self.width = w;
            self.height = h;
        }
        self.maximized = false;
        self.prev_maximized = false;
        self.dragging = false;
        self.resizing = false;
    }

    pub fn maximize(&mut self, container_w: Px, container_h: Px) {
        if self.saved_rect.is_none() {
            self.saved_rect = Some((self.x, self.y, self.width, self.height));
        }
        self.x = 0.0;
        self.y = 0.0;
        self.width = container_w;
        self.height = container_h;
        self.maximized = true;
        self.minimized = false;
        self.prev_maximized = false;
        self.dragging = false;
        self.resizing = false;
        self.show_controls = true;
    }

    pub fn restore(&mut self) {
        if let Some((x, y, w, h)) = self.saved_rect.take() {
            self.x = x;
            self.y = y;
            self.width = w;
            self.height = h;
        }
        self.maximized = false;
        self.minimized = false;
        self.prev_maximized = false;
        self.dragging = false;
        self.resizing = false;
        self.show_controls = true;
    }

    pub fn maximize_restore(&mut self, container_w: Px, container_h: Px) {
        if self.maximized {
            self.restore();
        } else {
            self.maximize(container_w, container_h);
        }
    }

    pub fn minimize_height(&self) -> Px {
        WINDOW_TITLE_HEIGHT
    }

    pub fn measured_size(&self) -> Size {
        let tw = SimpleFontMetrics.measure(&self.title, 12.0).w + 16.0;
        Size::new(self.width.max(tw), self.height)
    }
}

impl Default for MDIWindow {
    fn default() -> Self {
        Self::new("")
    }
}

impl Component for MDIWindow {
    fn class_name(&self) -> &'static str {
        "flexlib.containers.MDIWindow"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.title.clone();
        n.button_mode = true;
        n.mouse_children = true;
        n.selected = self.has_focus;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.title.clone();
        n.selected = self.has_focus;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        // 使用 iced 固定的 width/height 时以实际布局尺寸为准；位置由组件自身 x/y 决定。
        self.width = w;
        self.height = h;
        let n = ctx.tree.node_mut(id);
        n.pos = (self.x, self.y);
        n.actual = Size::new(w, h);
        n.selected = self.has_focus;
        n.style_overrides
            .insert("mdi_minimized".into(), StyleValue::Bool(self.minimized));
        n.style_overrides
            .insert("mdi_maximized".into(), StyleValue::Bool(self.maximized));
        n.style_overrides
            .insert("mdi_controls".into(), StyleValue::Bool(self.show_controls));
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

pub struct MDICanvas {
    pub windows: Vec<String>,
    pub active: usize,
    pub clicks: usize,
    pub window_width: Px,
    pub window_height: Px,
    pub cascade: Px,
}

impl MDICanvas {
    pub fn new() -> Self {
        Self {
            windows: Vec::new(),
            active: 0,
            clicks: 0,
            window_width: 180.0,
            window_height: 120.0,
            cascade: 20.0,
        }
    }
    pub fn with_windows(mut self, windows: Vec<String>) -> Self {
        self.windows = windows;
        self
    }
    pub fn add_window(&mut self, title: impl Into<String>) {
        self.windows.push(title.into());
    }
    pub fn active_window(&self) -> Option<&str> {
        self.windows
            .get(self.active.min(self.windows.len().saturating_sub(1)))
            .map(|s| s.as_str())
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.windows.len() {
            self.active = index;
            true
        } else {
            false
        }
    }
    pub fn measure_canvas(&self) -> Size {
        let n = self.windows.len().max(1);
        let w = (self.window_width + self.cascade * (n - 1) as Px).max(320.0);
        let h = (self.window_height + self.cascade * (n - 1) as Px).max(240.0);
        Size::new(w, h)
    }
}

impl Default for MDICanvas {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for MDICanvas {
    fn class_name(&self) -> &'static str {
        "flexlib.containers.MDICanvas"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
        for (i, title) in self.windows.iter().enumerate() {
            let child = ctx.tree.add_node("flexlib.containers.MDIWindow");
            let cn = ctx.tree.node_mut(child);
            cn.text = title.clone();
            cn.pos = (i as Px * self.cascade, i as Px * self.cascade);
            cn.explicit = Size::new(self.window_width, self.window_height);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.button_mode = true;
            cn.mouse_children = false;
            cn.selected = i == self.active.min(self.windows.len().saturating_sub(1));
            ctx.tree.add_child(id, child);
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_canvas()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        // 只管理由 `windows` 列表创建的内部窗口节点；通过 iced `custom_with`
        // 挂载的真实 MDIWindow 子组件自行维护位置与焦点样式。
        let synthetic = self.windows.len();
        for (i, c) in ctx
            .tree
            .node(id)
            .children
            .clone()
            .into_iter()
            .take(synthetic)
            .enumerate()
        {
            let n = ctx.tree.node_mut(c);
            n.pos = (i as Px * self.cascade, i as Px * self.cascade);
            n.actual = Size::new(self.window_width, self.window_height);
            n.selected = i == self.active.min(self.windows.len().saturating_sub(1));
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            if !self.windows.is_empty() {
                self.active = (self.active + 1) % self.windows.len();
            }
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
