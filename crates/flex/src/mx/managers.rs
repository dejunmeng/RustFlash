//! mx.managers.*：Flex 管理器族（Popup / ToolTip / Drag / Focus / Cursor / System）。
//!
//! 各管理器实现为轻量 `Component`（`class_name` 为对应 `mx.managers.*`），
//! 自身不占布局空间，通过自绘与节点树操作体现 Flex 行为：
//! - `PopUpManager`：弹出层栈、模态标记、居中定位、置顶、移除。
//! - `ToolTipManager`：提示文本、`show_delay`(500)/`hide_delay`(100)、
//!   `enabled`(true)、显示/隐藏。
//! - `DragManager`：`do_drag`/`accept_drag_drop`/`end_drag`、拖放动作与目标、代理文本。
//! - `FocusManager`：`focus` 焦点节点、`default_button`、Tab 顺序切换、
//!   `show_focus_indicator`。
//! - `CursorManager`：当前光标、忙光标计数。
//! - `SystemManager`：屏幕尺寸与帧计数。

use crate::core::{
    BuildCtx, Component, DirtyFlags, DrawOp, DrawScene, EdgeMetrics, Event, EventKind, LayoutCtx,
    NodeId, Px, SimpleFontMetrics, Size, TextMeasurer, Tree,
};

// ---------------------------------------------------------------------------
// PopUpManager
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PopUpEntry {
    pub node: NodeId,
    pub modal: bool,
    /// 是否居中放置（`centerPopUp`）。
    pub centered: bool,
}

/// 弹窗默认样式：z 序、居中、模态标志。
#[derive(Clone, Debug)]
pub struct PopUpManager {
    pub popups: Vec<PopUpEntry>,
    pub top_level_popup: Option<NodeId>,
    /// 屏幕/根容器尺寸（用于居中）。
    pub stage_size: Size,
    pub num_modal_popus: usize,
}

impl Default for PopUpManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PopUpManager {
    pub fn new() -> Self {
        Self {
            popups: Vec::new(),
            top_level_popup: None,
            stage_size: Size::default(),
            num_modal_popus: 0,
        }
    }

    /// 创建一个弹出层（把 `child` 节点挂到 `owner` 下并登记）。
    pub fn create_popup(
        &mut self,
        tree: &mut Tree,
        owner: NodeId,
        child: NodeId,
        modal: bool,
        centered: bool,
    ) -> PopUpEntry {
        if !tree.contains(owner, child) {
            tree.add_child(owner, child);
        }
        let entry = PopUpEntry { node: child, modal, centered };
        self.popups.push(entry);
        self.top_level_popup = Some(child);
        if modal {
            self.num_modal_popus += 1;
        }
        if centered {
            self.center_on(tree, owner, child, self.stage_size);
        }
        tree.node_mut(owner).dirty.insert(DirtyFlags::DISPLAY_LIST);
        entry
    }

    fn center_on(&self, tree: &mut Tree, owner: NodeId, child: NodeId, size: Size) {
        let (w, h) = {
            let n = tree.node(owner);
            let sw = if size.w > 0.0 { size.w } else { n.actual.w };
            let sh = if size.h > 0.0 { size.h } else { n.actual.h };
            (sw, sh)
        };
        let (cw, ch) = {
            let cn = tree.node(child);
            let cw = if cn.actual.w > 0.0 { cn.actual.w } else { cn.explicit.w };
            let ch = if cn.actual.h > 0.0 { cn.actual.h } else { cn.explicit.h };
            (cw, ch)
        };
        let cn = tree.node_mut(child);
        cn.pos = (((w - cw) / 2.0).max(0.0), ((h - ch) / 2.0).max(0.0));
        cn.include_in_layout = false;
    }

    /// `centerPopUp(popUp)`：按当前舞台尺寸重新居中。
    pub fn center_popup(&mut self, tree: &mut Tree, owner: NodeId, popup: NodeId) {
        self.center_on(tree, owner, popup, self.stage_size);
    }

    /// `removePopUp(popUp)`：从栈中移除并断开节点树。
    pub fn remove_popup(&mut self, tree: &mut Tree, popup: NodeId) -> bool {
        let Some(idx) = self.popups.iter().position(|e| e.node == popup) else {
            return false;
        };
        let entry = self.popups.remove(idx);
        if entry.modal {
            self.num_modal_popus = self.num_modal_popus.saturating_sub(1);
        }
        // 断开父链。
        for id in tree.ids() {
            if tree.contains(id, popup) {
                tree.remove_child(id, popup);
                break;
            }
        }
        self.top_level_popup = self.popups.last().map(|e| e.node);
        true
    }

    /// `bringToFront(popUp)`：置顶。
    pub fn bring_to_front(&mut self, tree: &mut Tree, popup: NodeId) -> bool {
        let Some(idx) = self.popups.iter().position(|e| e.node == popup) else {
            return false;
        };
        let entry = self.popups.remove(idx);
        self.popups.push(entry);
        // 若在父节点下，调整子序号。
        for id in tree.ids() {
            if tree.contains(id, popup) {
                let n = tree.node(id).children.len();
                tree.set_child_index(id, popup, n.saturating_sub(1));
                break;
            }
        }
        self.top_level_popup = Some(popup);
        true
    }

    pub fn is_popup(&self, node: NodeId) -> bool {
        self.popups.iter().any(|e| e.node == node)
    }
    pub fn is_modal(&self, node: NodeId) -> bool {
        self.popups.iter().any(|e| e.node == node && e.modal)
    }
    pub fn popup_count(&self) -> usize {
        self.popups.len()
    }
    pub fn has_modal(&self) -> bool {
        self.num_modal_popus > 0
    }
}

impl Component for PopUpManager {
    fn class_name(&self) -> &'static str {
        "mx.managers.PopUpManager"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.mouse_children = false;
        n.explicit = Size::new(0.0, 0.0);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        if self.stage_size.w == 0.0 || self.stage_size.h == 0.0 {
            self.stage_size = Size::new(w, h);
        }
        let owner = id;
        for entry in self.popups.clone() {
            if entry.centered {
                self.center_on(ctx.tree, owner, entry.node, self.stage_size);
            }
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

// ---------------------------------------------------------------------------
// ToolTipManager
// ---------------------------------------------------------------------------

pub const TOOLTIP_SHOW_DELAY: f64 = 500.0;
pub const TOOLTIP_HIDE_DELAY: f64 = 100.0;

#[derive(Clone, Debug)]
pub struct ToolTipManager {
    pub enabled: bool,
    pub show_delay: f64,
    pub hide_delay: f64,
    pub tool_tip: Option<String>,
    /// 提示框位置（舞台坐标）。
    pub x: Px,
    pub y: Px,
    pub width: Px,
    pub height: Px,
    pub font_size: Px,
    pub visible: bool,
    /// 已连续悬停时间（毫秒，用于 showDelay 判断）。
    pub hover_time: f64,
    pub show_count: usize,
}

impl Default for ToolTipManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolTipManager {
    pub fn new() -> Self {
        Self {
            enabled: true,
            show_delay: TOOLTIP_SHOW_DELAY,
            hide_delay: TOOLTIP_HIDE_DELAY,
            tool_tip: None,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            font_size: 11.0,
            visible: false,
            hover_time: 0.0,
            show_count: 0,
        }
    }

    /// 请求显示提示（需积累 `show_delay` 后才真正可见）。
    pub fn request_tool_tip(&mut self, text: &str, x: Px, y: Px) {
        if !self.enabled {
            return;
        }
        if self.tool_tip.as_deref() != Some(text) {
            self.tool_tip = Some(text.to_string());
            self.hover_time = 0.0;
            self.visible = false;
        }
        self.x = x;
        self.y = y;
    }

    /// 立即显示（跳过延迟）。
    pub fn show_tool_tip(&mut self, text: &str, x: Px, y: Px) {
        if !self.enabled {
            return;
        }
        self.tool_tip = Some(text.to_string());
        self.x = x;
        self.y = y;
        self.visible = true;
        self.show_count += 1;
        let m = SimpleFontMetrics.measure(text, self.font_size);
        self.width = m.w + 8.0;
        self.height = m.h + 4.0;
    }

    pub fn hide_tool_tip(&mut self) {
        self.visible = false;
        self.tool_tip = None;
        self.hover_time = 0.0;
    }

    /// 推进悬停计时（毫秒）；达到 `show_delay` 后可见。
    pub fn tick(&mut self, dt_ms: f64) {
        if !self.enabled || self.visible {
            return;
        }
        let Some(text) = self.tool_tip.clone() else {
            return;
        };
        self.hover_time += dt_ms;
        if self.hover_time >= self.show_delay {
            let (x, y) = (self.x, self.y);
            self.show_tool_tip(&text, x, y);
        }
    }
}

impl Component for ToolTipManager {
    fn class_name(&self) -> &'static str {
        "mx.managers.ToolTipManager"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.explicit = Size::new(0.0, 0.0);
        n.mouse_children = false;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        if !self.visible {
            ctx.tree.node_mut(id).custom_draw = None;
            return;
        }
        let Some(text) = self.tool_tip.clone() else {
            ctx.tree.node_mut(id).custom_draw = None;
            return;
        };
        let m = SimpleFontMetrics.measure(&text, self.font_size);
        self.width = m.w + 8.0;
        self.height = m.h + 4.0;
        let ops = vec![
            DrawOp::Rect {
                x: self.x,
                y: self.y,
                w: self.width,
                h: self.height,
                fill: Some(0xFFFFFFE1),
                border: Some((0xFF000000, 1.0)),
            },
            DrawOp::Text {
                pivot_x: self.x + 4.0,
                pivot_y: self.y + 2.0,
                offset_x: 0.0,
                offset_y: 0.0,
                text,
                w: m.w,
                h: m.h,
                size: self.font_size,
                color: 0xFF000000,
                angle_deg: 0.0,
            },
        ];
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

// ---------------------------------------------------------------------------
// DragManager
// ---------------------------------------------------------------------------

/// `mx.managers.DragManager` 的拖放动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragAction {
    None,
    Copy,
    Move,
    Link,
}

impl DragAction {
    pub fn as_str(self) -> &'static str {
        match self {
            DragAction::None => "none",
            DragAction::Copy => "copy",
            DragAction::Move => "move",
            DragAction::Link => "link",
        }
    }
}

#[derive(Clone, Debug)]
pub struct DragManager {
    pub is_dragging: bool,
    pub drag_source: Option<NodeId>,
    pub drag_target: Option<NodeId>,
    pub action: DragAction,
    pub allow_move: bool,
    pub allow_copy: bool,
    pub allow_link: bool,
    /// 代理显示内容（文本）。
    pub proxy_text: String,
    pub proxy_x: Px,
    pub proxy_y: Px,
    pub drop_parent: Option<NodeId>,
    pub do_drop_count: usize,
}

impl Default for DragManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DragManager {
    pub fn new() -> Self {
        Self {
            is_dragging: false,
            drag_source: None,
            drag_target: None,
            action: DragAction::None,
            allow_move: true,
            allow_copy: false,
            allow_link: false,
            proxy_text: String::new(),
            proxy_x: 0.0,
            proxy_y: 0.0,
            drop_parent: None,
            do_drop_count: 0,
        }
    }

    /// `doDrag(dragInitiator, dragSource, mouseEvent, ...)` 的简化入口。
    pub fn do_drag(
        &mut self,
        source: NodeId,
        proxy_text: impl Into<String>,
        allow_move: bool,
        allow_copy: bool,
        allow_link: bool,
    ) {
        self.is_dragging = true;
        self.drag_source = Some(source);
        self.drag_target = None;
        self.proxy_text = proxy_text.into();
        self.allow_move = allow_move;
        self.allow_copy = allow_copy;
        self.allow_link = allow_link;
        self.action = DragAction::None;
    }

    /// `acceptDragDrop(target, dragAction)`：接受拖放。
    pub fn accept_drag_drop(&mut self, target: NodeId, action: DragAction) -> bool {
        if !self.is_dragging {
            return false;
        }
        let ok = match action {
            DragAction::Copy => self.allow_copy,
            DragAction::Move => self.allow_move,
            DragAction::Link => self.allow_link,
            DragAction::None => true,
        };
        if ok {
            self.drag_target = Some(target);
            self.action = action;
        }
        ok
    }

    /// `showFeedback(feedback)`：显示拖放反馈，返回可用动作。
    pub fn show_feedback(&mut self, x: Px, y: Px) -> DragAction {
        self.proxy_x = x;
        self.proxy_y = y;
        if self.action != DragAction::None {
            self.action
        } else if self.allow_move {
            DragAction::Move
        } else if self.allow_copy {
            DragAction::Copy
        } else {
            DragAction::None
        }
    }

    /// `endDrag()`：结束拖动；返回落点（目标, 动作）。
    pub fn end_drag(&mut self) -> Option<(NodeId, DragAction)> {
        if !self.is_dragging {
            return None;
        }
        let result = self
            .drag_target
            .map(|t| (t, self.action))
            .filter(|(_, a)| *a != DragAction::None);
        if result.is_some() {
            self.do_drop_count += 1;
        }
        self.is_dragging = false;
        self.drag_source = None;
        self.drag_target = None;
        self.action = DragAction::None;
        result
    }
}

impl Component for DragManager {
    fn class_name(&self) -> &'static str {
        "mx.managers.DragManager"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).explicit = Size::new(0.0, 0.0);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

// ---------------------------------------------------------------------------
// FocusManager
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct FocusManager {
    pub focus: Option<NodeId>,
    pub default_button: Option<NodeId>,
    pub show_focus_indicator: bool,
    pub focus_history: Vec<NodeId>,
}

impl Default for FocusManager {
    fn default() -> Self {
        Self::new()
    }
}

impl FocusManager {
    pub fn new() -> Self {
        Self {
            focus: None,
            default_button: None,
            show_focus_indicator: true,
            focus_history: Vec::new(),
        }
    }
    pub fn set_focus(&mut self, node: NodeId) {
        if self.focus != Some(node) {
            if let Some(prev) = self.focus {
                self.focus_history.push(prev);
            }
        }
        self.focus = Some(node);
    }
    pub fn clear_focus(&mut self) {
        self.focus = None;
    }
    pub fn get_focus(&self) -> Option<NodeId> {
        self.focus
    }
    /// 在给定候选列表里切换到下一个/上一个焦点（Tab / Shift+Tab）。
    pub fn focus_next(&mut self, candidates: &[NodeId]) -> Option<NodeId> {
        self.step_focus(candidates, 1)
    }
    pub fn focus_previous(&mut self, candidates: &[NodeId]) -> Option<NodeId> {
        self.step_focus(candidates, -1)
    }
    fn step_focus(&mut self, candidates: &[NodeId], dir: i32) -> Option<NodeId> {
        if candidates.is_empty() {
            self.focus = None;
            return None;
        }
        let cur = self.focus.and_then(|f| candidates.iter().position(|c| *c == f));
        let next = match cur {
            Some(i) => {
                let n = candidates.len() as i32;
                (((i as i32 + dir) % n + n) % n) as usize
            }
            None => {
                if dir >= 0 {
                    0
                } else {
                    candidates.len() - 1
                }
            }
        };
        let node = candidates[next];
        self.set_focus(node);
        Some(node)
    }
}

impl Component for FocusManager {
    fn class_name(&self) -> &'static str {
        "mx.managers.FocusManager"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).explicit = Size::new(0.0, 0.0);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
    }
    fn on_event(&mut self, _id: NodeId, _ctx: &mut BuildCtx, ev: &Event) {
        if matches!(ev.kind, EventKind::Click | EventKind::FocusIn) {
            if let Some(n) = ev.target {
                self.set_focus(n);
            }
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

// ---------------------------------------------------------------------------
// CursorManager
// ---------------------------------------------------------------------------

/// 光标种类（对应 `mx.managers.CursorManager` 常用常量为简化封装）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Arrow,
    Hand,
    IBeam,
    Crosshair,
    Busy,
}

#[derive(Clone, Debug)]
pub struct CursorManager {
    pub current_cursor: Cursor,
    pub previous_cursor: Cursor,
    pub busy_count: usize,
    pub show_busy_cursor: bool,
}

impl Default for CursorManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CursorManager {
    pub fn new() -> Self {
        Self {
            current_cursor: Cursor::Arrow,
            previous_cursor: Cursor::Arrow,
            busy_count: 0,
            show_busy_cursor: false,
        }
    }
    /// 设置光标并返回变化前光标。
    pub fn set_cursor(&mut self, cursor: Cursor) -> Cursor {
        let prev = self.current_cursor;
        self.previous_cursor = prev;
        self.current_cursor = cursor;
        prev
    }
    /// 进入忙状态（多次调用累加，最终光标为 `Busy`）。
    pub fn set_busy_cursor(&mut self, value: bool) {
        if value {
            self.busy_count += 1;
        } else {
            self.busy_count = self.busy_count.saturating_sub(1);
        }
        self.show_busy_cursor = self.busy_count > 0;
        if self.show_busy_cursor {
            self.current_cursor = Cursor::Busy;
        } else if self.current_cursor == Cursor::Busy {
            self.current_cursor = Cursor::Arrow;
        }
    }
    pub fn remove_busy_cursor(&mut self) {
        self.set_busy_cursor(false);
    }
}

impl Component for CursorManager {
    fn class_name(&self) -> &'static str {
        "mx.managers.CursorManager"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).explicit = Size::new(0.0, 0.0);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
    }
    fn view_metrics(&self, _id: NodeId, _ctx: &LayoutCtx) -> EdgeMetrics {
        EdgeMetrics::default()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

// ---------------------------------------------------------------------------
// SystemManager
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct SystemManager {
    pub screen: Size,
    pub total_frames: u64,
    pub allow_domain_memory: bool,
}

impl Default for SystemManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemManager {
    pub fn new() -> Self {
        Self {
            screen: Size::new(1440.0, 900.0),
            total_frames: 0,
            allow_domain_memory: false,
        }
    }
    pub fn advance_frame(&mut self) {
        self.total_frames += 1;
    }
}

impl Component for SystemManager {
    fn class_name(&self) -> &'static str {
        "mx.managers.SystemManager"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).explicit = Size::new(0.0, 0.0);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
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

    fn downcast<'a, T: 'static>(root: &'a UiRoot, id: NodeId) -> &'a T {
        root.component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<T>())
            .unwrap()
    }

    #[test]
    fn popup_manager_stacks_and_centers() {
        let mut root = UiRoot::new(400.0, 300.0);
        let mgr = root.mount(Some(Box::new(PopUpManager::new())), None);
        root.validate();
        let popup = root.tree.add_node("mx.containers.Panel");
        {
            let n = root.tree.node_mut(popup);
            n.explicit = Size::new(100.0, 50.0);
            n.actual = Size::new(100.0, 50.0);
        }
        let mut boxed = root.take_component(mgr).unwrap();
        let entry = {
            let m = boxed.as_any_mut().unwrap().downcast_mut::<PopUpManager>().unwrap();
            m.stage_size = Size::new(400.0, 300.0);
            m.create_popup(&mut root.tree, mgr, popup, true, true)
        };
        root.put_component(mgr, boxed);
        assert!(entry.modal);
        assert_eq!(root.tree.node(popup).pos, (150.0, 125.0));
        let m = downcast::<PopUpManager>(&root, mgr);
        assert_eq!(m.popup_count(), 1);
        assert!(m.has_modal());
        assert!(m.is_modal(popup));

        // 第二个弹窗置顶。
        let popup2 = root.tree.add_node("mx.controls.Label");
        let mut boxed = root.take_component(mgr).unwrap();
        {
            let m = boxed.as_any_mut().unwrap().downcast_mut::<PopUpManager>().unwrap();
            m.create_popup(&mut root.tree, mgr, popup2, false, false);
            assert!(m.bring_to_front(&mut root.tree, popup));
            assert_eq!(m.top_level_popup, Some(popup));
            assert!(m.remove_popup(&mut root.tree, popup));
            assert_eq!(m.popup_count(), 1);
            assert!(!m.has_modal());
        }
        root.put_component(mgr, boxed);
    }

    #[test]
    fn tooltip_manager_delay_and_drawing() {
        let mut root = UiRoot::new(400.0, 300.0);
        let id = root.mount(Some(Box::new(ToolTipManager::new())), None);
        root.validate();
        {
            let comp = root.component_mut(id).unwrap().as_any_mut().unwrap();
            let m = comp.downcast_mut::<ToolTipManager>().unwrap();
            m.request_tool_tip("Hello", 10.0, 20.0);
            assert!(!m.visible);
            m.tick(400.0);
            assert!(!m.visible);
            m.tick(100.0);
            assert!(m.visible);
            assert_eq!(m.show_count, 1);
            assert!(m.width > 0.0);
        }
        root.tree.node_mut(id).dirty.insert(DirtyFlags::DISPLAY_LIST);
        root.validate();
        assert!(root.tree.node(id).custom_draw.is_some());
        {
            let comp = root.component_mut(id).unwrap().as_any_mut().unwrap();
            let m = comp.downcast_mut::<ToolTipManager>().unwrap();
            m.hide_tool_tip();
        }
        root.tree.node_mut(id).dirty.insert(DirtyFlags::DISPLAY_LIST);
        root.validate();
        assert!(root.tree.node(id).custom_draw.is_none());
        // disabled 时不显示。
        let mut m = ToolTipManager::new();
        m.enabled = false;
        m.show_tool_tip("x", 0.0, 0.0);
        assert!(!m.visible);
    }

    #[test]
    fn drag_manager_flow() {
        let mut root = UiRoot::new(300.0, 200.0);
        let id = root.mount(Some(Box::new(DragManager::new())), None);
        root.validate();
        let src = root.tree.add_node("mx.controls.Button");
        let dst = root.tree.add_node("mx.containers.Tile");
        {
            let comp = root.component_mut(id).unwrap().as_any_mut().unwrap();
            let m = comp.downcast_mut::<DragManager>().unwrap();
            m.do_drag(src, "item", true, true, false);
            assert!(m.is_dragging);
            assert!(!m.accept_drag_drop(dst, DragAction::Link));
            assert!(m.accept_drag_drop(dst, DragAction::Copy));
            assert_eq!(m.show_feedback(50.0, 60.0), DragAction::Copy);
            let (target, action) = m.end_drag().unwrap();
            assert_eq!(target, dst);
            assert_eq!(action, DragAction::Copy);
            assert!(!m.is_dragging);
            assert_eq!(m.do_drop_count, 1);
            assert!(m.end_drag().is_none());
        }
    }

    #[test]
    fn focus_and_cursor_managers() {
        let mut fm = FocusManager::new();
        let a: NodeId = 1;
        let b: NodeId = 2;
        let c: NodeId = 3;
        assert_eq!(fm.focus_next(&[a, b, c]), Some(a));
        assert_eq!(fm.focus_next(&[a, b, c]), Some(b));
        assert_eq!(fm.focus_previous(&[a, b, c]), Some(a));
        assert_eq!(fm.focus_previous(&[a, b, c]), Some(c));
        fm.clear_focus();
        assert!(fm.get_focus().is_none());

        let mut cm = CursorManager::new();
        assert_eq!(cm.set_cursor(Cursor::Hand), Cursor::Arrow);
        assert_eq!(cm.current_cursor, Cursor::Hand);
        cm.set_busy_cursor(true);
        assert_eq!(cm.current_cursor, Cursor::Busy);
        cm.set_busy_cursor(true);
        cm.set_busy_cursor(false);
        assert_eq!(cm.current_cursor, Cursor::Busy);
        cm.remove_busy_cursor();
        assert_eq!(cm.current_cursor, Cursor::Arrow);
    }

    #[test]
    fn system_manager_frames() {
        let mut sm = SystemManager::new();
        sm.advance_frame();
        assert_eq!(sm.total_frames, 1);
        assert_eq!(sm.screen.w, 1440.0);
    }
}
