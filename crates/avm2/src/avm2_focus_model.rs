//! Clean-room, std-only model of AVM2 focus and mouse/keyboard event targeting.
//!
//! This module is a standalone vertical slice for later integration into the
//! `RustFlash` AVM2 runtime. It models:
//!
//! * display-tree hit picking (reverse child order, `mouseEnabled` /
//!   `mouseChildren`, visibility, masks, hit-test bounds),
//! * mouse event sequences (move / over / out, roll over / out, down / up,
//!   click, double-click, releaseOutside, wheel) with drag capture,
//! * stage focus assignment, tab order, `tabEnabled` / `tabIndex`,
//!   `focusIn` / `focusOut` / `mouseFocusChange` / `keyFocusChange`,
//! * keyboard propagation to the focused object,
//! * TextField focus / selection / editing hooks,
//! * bubbling, capture-path recording and cancelable-event integration.
//!
//! The model is deliberately host-neutral: nodes carry global-space hit
//! bounds supplied by the host (the host owns matrices and rendering), and
//! events are recorded in an ordered log instead of being dispatched to AVM2
//! objects. A `preventDefault` hook stands in for AVM2 event listeners.

use std::collections::HashMap;

/// Stable identifier of a display node inside the hub.
pub type NodeId = u64;

/// A point in global (stage) coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Self {
        Point { x, y }
    }
}

/// An axis-aligned rectangle in global coordinates.
///
/// Negative width/height are normalized so that `contains` behaves like a
/// Flash bounding box regardless of how the host computed the rect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Rect { x, y, width, height }
    }

    fn min_x(&self) -> f64 {
        if self.width >= 0.0 { self.x } else { self.x + self.width }
    }

    fn min_y(&self) -> f64 {
        if self.height >= 0.0 { self.y } else { self.y + self.height }
    }

    fn max_x(&self) -> f64 {
        if self.width >= 0.0 { self.x + self.width } else { self.x }
    }

    fn max_y(&self) -> f64 {
        if self.height >= 0.0 { self.y + self.height } else { self.y }
    }

    /// Half-open containment test: left/top edges included, right/bottom excluded.
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.min_x() && p.x < self.max_x() && p.y >= self.min_y() && p.y < self.max_y()
    }

    pub fn is_empty(&self) -> bool {
        self.min_x() >= self.max_x() || self.min_y() >= self.max_y()
    }
}

/// Broad category of a display node. Only `Shape` is non-interactive for
/// picking purposes (it never receives events itself; its parent does).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Stage,
    Container,
    Button,
    TextField,
    Shape,
}

/// Mouse buttons modeled by the hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

/// Frequently used Flash key codes (subset; hosts may pass any `u32`).
pub mod key_code {
    pub const BACKSPACE: u32 = 8;
    pub const TAB: u32 = 9;
    pub const ENTER: u32 = 13;
    pub const SHIFT: u32 = 16;
    pub const LEFT: u32 = 37;
    pub const UP: u32 = 38;
    pub const RIGHT: u32 = 39;
    pub const DOWN: u32 = 40;
    pub const DELETE: u32 = 46;
}

/// TextField state used by the focus/selection/editing hooks.
///
/// Indices are Unicode scalar values (chars), matching the companion
/// `avm2_textfield` model rather than UTF-16 code units.
#[derive(Clone, Debug, PartialEq)]
pub struct TextFieldState {
    pub editable: bool,
    pub selectable: bool,
    pub text: String,
    pub selection_start: usize,
    pub selection_end: usize,
    pub caret_index: usize,
}

impl TextFieldState {
    pub fn new(text: impl Into<String>) -> Self {
        TextFieldState {
            editable: true,
            selectable: true,
            text: text.into(),
            selection_start: 0,
            selection_end: 0,
            caret_index: 0,
        }
    }

    pub fn char_count(&self) -> usize {
        self.text.chars().count()
    }

    /// Clamped selection setter. Reversed ranges are swapped.
    pub fn set_selection(&mut self, start: usize, end: usize) {
        let len = self.char_count();
        let (mut a, mut b) = (start.min(len), end.min(len));
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        self.selection_start = a;
        self.selection_end = b;
        self.caret_index = b;
    }

    pub fn selected_text(&self) -> String {
        self.text
            .chars()
            .skip(self.selection_start)
            .take(self.selection_end - self.selection_start)
            .collect()
    }

    /// Replace the current selection with `s` (default key-down action).
    /// Returns the new caret index.
    pub fn insert_text(&mut self, s: &str) -> usize {
        let start = self.selection_start.min(self.selection_end);
        let end = self.selection_end.max(self.selection_start);
        let mut chars: Vec<char> = self.text.chars().collect();
        let tail: Vec<char> = chars.split_off(end.min(chars.len()));
        chars.truncate(start.min(chars.len()));
        chars.extend(s.chars());
        chars.extend(tail);
        self.text = chars.into_iter().collect();
        let caret = start + s.chars().count();
        self.selection_start = caret;
        self.selection_end = caret;
        self.caret_index = caret;
        caret
    }
}

/// A display node. `children` is stored back-to-front (index 0 = bottom),
/// matching the render list; picking iterates it in reverse.
#[derive(Clone, Debug)]
pub struct Node {
    pub id: NodeId,
    pub name: String,
    pub kind: NodeKind,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    /// Global-space hit bounds supplied by the host.
    pub bounds: Rect,
    pub visible: bool,
    pub mouse_enabled: bool,
    pub mouse_children: bool,
    /// Mask child (`clipDepth > 0`): never picked itself.
    pub is_mask: bool,
    /// Maskee: the object being masked; never picked itself.
    pub is_maskee: bool,
    pub double_click_enabled: bool,
    /// `None` means "use the default for the node kind / tabIndex presence".
    pub tab_enabled: Option<bool>,
    pub tab_index: Option<i32>,
    pub focused: bool,
    pub text_field: Option<TextFieldState>,
}

impl Node {
    /// Effective `tabEnabled`: explicit flag wins, otherwise a `tabIndex`
    /// implies tabbability, otherwise buttons/text fields default to true.
    pub fn effective_tab_enabled(&self) -> bool {
        self.tab_enabled.unwrap_or(
            self.tab_index.is_some()
                || matches!(self.kind, NodeKind::Button | NodeKind::TextField),
        )
    }

    /// Shapes are non-interactive: a hit on a shape is absorbed by (or
    /// propagated through) its parent container instead of targeting the shape.
    pub fn is_interactive(&self) -> bool {
        !matches!(self.kind, NodeKind::Shape)
    }
}

/// Result of picking one node (before composition with its parent).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Hit(NodeId),
    PropagateToParent,
    Miss,
}

/// The AVM2 event types produced by this model, with their Flash type names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventType {
    MouseDown,
    MouseUp,
    Click,
    DoubleClick,
    ReleaseOutside,
    MouseMove,
    MouseOver,
    MouseOut,
    RollOver,
    RollOut,
    MouseWheel,
    FocusIn,
    FocusOut,
    MouseFocusChange,
    KeyFocusChange,
    KeyDown,
    KeyUp,
}

impl EventType {
    pub fn type_name(self) -> &'static str {
        match self {
            EventType::MouseDown => "mouseDown",
            EventType::MouseUp => "mouseUp",
            EventType::Click => "click",
            EventType::DoubleClick => "doubleClick",
            EventType::ReleaseOutside => "releaseOutside",
            EventType::MouseMove => "mouseMove",
            EventType::MouseOver => "mouseOver",
            EventType::MouseOut => "mouseOut",
            EventType::RollOver => "rollOver",
            EventType::RollOut => "rollOut",
            EventType::MouseWheel => "mouseWheel",
            EventType::FocusIn => "focusIn",
            EventType::FocusOut => "focusOut",
            EventType::MouseFocusChange => "mouseFocusChange",
            EventType::KeyFocusChange => "keyFocusChange",
            EventType::KeyDown => "keyDown",
            EventType::KeyUp => "keyUp",
        }
    }

    /// Bubble flags mirror the Ruffle native event constructors:
    /// ordinary mouse events bubble; roll events are dispatched per node up
    /// to the lowest common ancestor instead of bubbling.
    pub fn bubbles(self) -> bool {
        !matches!(self, EventType::RollOver | EventType::RollOut)
    }

    /// Only the focus-change notification events and keyDown are cancelable.
    /// (Ruffle constructs native MouseEvents with cancelable = false.)
    pub fn cancelable(self) -> bool {
        matches!(
            self,
            EventType::MouseFocusChange | EventType::KeyFocusChange | EventType::KeyDown
        )
    }
}

/// A recorded event, including the full dispatch path.
///
/// `path` lists nodes in actual dispatch order: capture-phase ancestors
/// (root first), then the target, then (for bubbling events) bubble-phase
/// ancestors (target first). For roll events the path is the per-node
/// sequence from the target up to (but excluding) the lowest common ancestor
/// with `related`.
#[derive(Clone, Debug)]
pub struct InputEvent {
    pub kind: EventType,
    pub type_name: &'static str,
    pub target: NodeId,
    pub related: Option<NodeId>,
    pub button: Option<MouseButton>,
    pub key_code: u32,
    pub char_code: u32,
    pub delta: i32,
    pub bubbles: bool,
    pub cancelable: bool,
    pub default_prevented: bool,
    pub path: Vec<NodeId>,
}

/// Previous left-button click, used for double-click detection.
/// Mirrors Ruffle: a rapid second click near the previous one gets an odd
/// index and produces `doubleClick` instead of `click`.
#[derive(Clone, Copy, Debug)]
struct ClickData {
    pos: Point,
    time_ms: u64,
    index: u32,
}

/// Errors from tree mutation. The model never panics on malformed input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HubError {
    UnknownNode(NodeId),
    NotAContainer(NodeId),
    WouldCreateCycle(NodeId),
}

/// The focus + mouse/keyboard targeting hub.
pub struct FocusMouseHub {
    nodes: HashMap<NodeId, Node>,
    next_id: NodeId,
    stage: NodeId,
    hovered: Option<NodeId>,
    pressed: HashMap<MouseButton, NodeId>,
    mouse_down: bool,
    click_index: u32,
    last_click: Option<ClickData>,
    time_ms: u64,
    mouse_pos: Point,
    focus: Option<NodeId>,
    event_log: Vec<InputEvent>,
    prevent_default_hook: Option<Box<dyn FnMut(&InputEvent) -> bool>>,
}

impl FocusMouseHub {
    /// Create a hub with a single stage node covering a very large area.
    pub fn new() -> Self {
        let stage = Node {
            id: 1,
            name: "stage".to_string(),
            kind: NodeKind::Stage,
            parent: None,
            children: Vec::new(),
            bounds: Rect::new(-1.0e9, -1.0e9, 2.0e9, 2.0e9),
            visible: true,
            mouse_enabled: true,
            mouse_children: true,
            is_mask: false,
            is_maskee: false,
            double_click_enabled: true,
            tab_enabled: Some(true),
            tab_index: None,
            focused: false,
            text_field: None,
        };
        let mut nodes = HashMap::new();
        nodes.insert(stage.id, stage);
        FocusMouseHub {
            nodes,
            next_id: 2,
            stage: 1,
            hovered: None,
            pressed: HashMap::new(),
            mouse_down: false,
            click_index: 0,
            last_click: None,
            time_ms: 0,
            mouse_pos: Point::new(0.0, 0.0),
            focus: None,
            event_log: Vec::new(),
            prevent_default_hook: None,
        }
    }

    pub fn stage(&self) -> NodeId {
        self.stage
    }

    // ------------------------------------------------------------------
    // Tree management
    // ------------------------------------------------------------------

    /// Add a detached node and return its id.
    pub fn add_node(&mut self, kind: NodeKind, name: &str, bounds: Rect) -> NodeId {
        let id = self.next_id;
        self.next_id += 1;
        let text_field = if kind == NodeKind::TextField {
            Some(TextFieldState::new(""))
        } else {
            None
        };
        let node = Node {
            id,
            name: name.to_string(),
            kind,
            parent: None,
            children: Vec::new(),
            bounds,
            visible: true,
            mouse_enabled: true,
            mouse_children: true,
            is_mask: false,
            is_maskee: false,
            double_click_enabled: true,
            tab_enabled: None,
            tab_index: None,
            focused: false,
            text_field,
        };
        self.nodes.insert(id, node);
        id
    }

    /// Add `child` on top of `parent`'s children, reparenting if needed.
    pub fn add_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), HubError> {
        if !self.nodes.contains_key(&parent) || !self.nodes.contains_key(&child) {
            return Err(HubError::UnknownNode(if !self.nodes.contains_key(&parent) {
                parent
            } else {
                child
            }));
        }
        if child == self.stage || self.is_ancestor(child, parent) {
            return Err(HubError::WouldCreateCycle(child));
        }
        self.detach(child);
        self.nodes.get_mut(&parent).unwrap().children.push(child);
        self.nodes.get_mut(&child).unwrap().parent = Some(parent);
        Ok(())
    }

    /// Detach a node (and keep its subtree intact) from its parent.
    pub fn detach(&mut self, child: NodeId) -> bool {
        let Some(parent) = self.nodes.get(&child).and_then(|n| n.parent) else {
            return false;
        };
        if let Some(p) = self.nodes.get_mut(&parent) {
            p.children.retain(|&c| c != child);
        }
        if let Some(n) = self.nodes.get_mut(&child) {
            n.parent = None;
        }
        if self.hovered == Some(child) {
            self.hovered = None;
        }
        if self.focus == Some(child) {
            self.focus = None;
            if let Some(n) = self.nodes.get_mut(&child) {
                n.focused = false;
            }
        }
        self.pressed.retain(|_, &mut v| v != child);
        true
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.get_mut(&id)
    }

    pub fn children_of(&self, id: NodeId) -> Vec<NodeId> {
        self.nodes.get(&id).map(|n| n.children.clone()).unwrap_or_default()
    }

    pub fn parent_of(&self, id: NodeId) -> Option<NodeId> {
        self.nodes.get(&id).and_then(|n| n.parent)
    }

    pub fn set_visible(&mut self, id: NodeId, visible: bool) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.visible = visible;
        }
        // Hover is canceled when the hovered object becomes invisible.
        if !visible && self.hovered == Some(id) {
            self.hovered = None;
        }
    }

    pub fn set_mouse_enabled(&mut self, id: NodeId, value: bool) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.mouse_enabled = value;
        }
    }

    pub fn set_mouse_children(&mut self, id: NodeId, value: bool) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.mouse_children = value;
        }
    }

    pub fn set_bounds(&mut self, id: NodeId, bounds: Rect) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.bounds = bounds;
        }
    }

    pub fn set_tab_enabled(&mut self, id: NodeId, value: Option<bool>) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.tab_enabled = value;
        }
    }

    pub fn set_tab_index(&mut self, id: NodeId, value: Option<i32>) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.tab_index = value;
        }
    }

    pub fn set_double_click_enabled(&mut self, id: NodeId, value: bool) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.double_click_enabled = value;
        }
    }

    pub fn set_mask_flags(&mut self, id: NodeId, is_mask: bool, is_maskee: bool) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.is_mask = is_mask;
            n.is_maskee = is_maskee;
        }
    }

    pub fn hovered(&self) -> Option<NodeId> {
        self.hovered
    }

    pub fn pressed(&self, button: MouseButton) -> Option<NodeId> {
        self.pressed.get(&button).copied()
    }

    /// The object currently capturing the mouse (left button held down).
    pub fn captured(&self) -> Option<NodeId> {
        if self.mouse_down {
            self.pressed(MouseButton::Left)
        } else {
            None
        }
    }

    pub fn focus(&self) -> Option<NodeId> {
        self.focus
    }

    pub fn mouse_pos(&self) -> Point {
        self.mouse_pos
    }

    /// Host-supplied clock (milliseconds) used for double-click detection.
    pub fn set_time_ms(&mut self, ms: u64) {
        self.time_ms = ms;
    }

    /// Current click index of the last left-button press (parity selects
    /// `click` vs `doubleClick`).
    pub fn click_index(&self) -> u32 {
        self.click_index
    }

    pub fn events(&self) -> &[InputEvent] {
        &self.event_log
    }

    pub fn drain_events(&mut self) -> Vec<InputEvent> {
        std::mem::take(&mut self.event_log)
    }

    /// Install a `preventDefault` hook. Returning `true` cancels a cancelable
    /// event (stands in for an AVM2 listener calling `preventDefault()`).
    pub fn set_prevent_default_hook<F>(&mut self, hook: Option<F>)
    where
        F: FnMut(&InputEvent) -> bool + 'static,
    {
        self.prevent_default_hook = hook.map(|f| Box::new(f) as Box<dyn FnMut(&InputEvent) -> bool>);
    }

    fn is_ancestor(&self, maybe_ancestor: NodeId, id: NodeId) -> bool {
        let mut cur = self.nodes.get(&id).and_then(|n| n.parent);
        while let Some(cur_id) = cur {
            if cur_id == maybe_ancestor {
                return true;
            }
            cur = self.nodes.get(&cur_id).and_then(|n| n.parent);
        }
        false
    }

    // ------------------------------------------------------------------
    // Hit picking
    // ------------------------------------------------------------------

    /// Pick the topmost interactive target at global point `(x, y)`.
    /// Returns `None` when the stage itself would be the target.
    pub fn pick(&mut self, x: f64, y: f64) -> Option<NodeId> {
        self.mouse_pos = Point::new(x, y);
        let p = self.mouse_pos;
        let children = self.children_of(self.stage);
        for &child in children.iter().rev() {
            let res = self.pick_node(child, p);
            let combined = self.combine_with_parent(res, self.stage);
            if let Pick::Hit(target) = combined {
                if target != self.stage {
                    return Some(target);
                }
                // A stage target means "no target"; keep searching lower levels.
            }
        }
        None
    }

    fn pick_node(&self, id: NodeId, p: Point) -> Pick {
        let Some(node) = self.nodes.get(&id) else {
            return Pick::Miss;
        };
        if !node.visible || node.is_mask || node.is_maskee {
            return Pick::Miss;
        }
        // Interactive children first, then non-interactive shapes, each in
        // reverse render-list (topmost first) order.
        let interactive: Vec<NodeId> = node
            .children
            .iter()
            .rev()
            .copied()
            .filter(|&c| self.nodes.get(&c).is_some_and(Node::is_interactive))
            .collect();
        let non_interactive: Vec<NodeId> = node
            .children
            .iter()
            .rev()
            .copied()
            .filter(|&c| self.nodes.get(&c).is_some_and(|n| !n.is_interactive()))
            .collect();
        let mut found_propagate: Option<Pick> = None;
        for child in interactive.into_iter().chain(non_interactive) {
            let Some(child_node) = self.nodes.get(&child) else {
                continue;
            };
            if child_node.is_mask || child_node.is_maskee {
                continue;
            }
            let res = if child_node.is_interactive() {
                self.pick_node(child, p)
            } else if child_node.bounds.contains(p) {
                // A shape never targets itself: the container absorbs the hit
                // when mouseEnabled, otherwise the hit propagates upward.
                if node.mouse_enabled {
                    Pick::Hit(id)
                } else {
                    Pick::PropagateToParent
                }
            } else {
                Pick::Miss
            };
            match res {
                // A direct hit wins immediately over any earlier propagation.
                Pick::Hit(_) => return self.combine_with_parent(res, id),
                Pick::PropagateToParent => {
                    if found_propagate.is_none() {
                        found_propagate = Some(res);
                    }
                }
                Pick::Miss => {}
            }
        }
        if let Some(prop) = found_propagate {
            return self.combine_with_parent(prop, id);
        }
        // Own drawing/hit bounds are checked after all children.
        if node.bounds.contains(p) {
            if node.mouse_enabled {
                Pick::Hit(id)
            } else {
                Pick::PropagateToParent
            }
        } else {
            Pick::Miss
        }
    }

    /// Compose a child pick with the parent's `mouseChildren`/`mouseEnabled`
    /// flags (Ruffle `Avm2MousePick::combine_with_parent` semantics).
    fn combine_with_parent(&self, pick: Pick, parent: NodeId) -> Pick {
        let Some(parent_node) = self.nodes.get(&parent) else {
            return pick;
        };
        match pick {
            Pick::Hit(target) => {
                if parent_node.mouse_children {
                    Pick::Hit(target)
                } else if parent_node.mouse_enabled {
                    Pick::Hit(parent)
                } else {
                    Pick::PropagateToParent
                }
            }
            Pick::PropagateToParent => {
                if parent_node.mouse_enabled {
                    Pick::Hit(parent)
                } else {
                    Pick::PropagateToParent
                }
            }
            Pick::Miss => Pick::Miss,
        }
    }

    /// Lowest common ancestor of two nodes (inclusive of either node).
    pub fn lowest_common_ancestor(&self, a: NodeId, b: NodeId) -> Option<NodeId> {
        let mut ancestors = Vec::new();
        let mut cur = Some(a);
        while let Some(id) = cur {
            ancestors.push(id);
            cur = self.nodes.get(&id).and_then(|n| n.parent);
        }
        let mut cur = Some(b);
        while let Some(id) = cur {
            if ancestors.contains(&id) {
                return Some(id);
            }
            cur = self.nodes.get(&id).and_then(|n| n.parent);
        }
        None
    }

    fn roll_path(&self, target: NodeId, related: Option<NodeId>) -> Vec<NodeId> {
        let lca = related.and_then(|r| self.lowest_common_ancestor(target, r));
        let mut path = Vec::new();
        let mut cur = Some(target);
        while let Some(id) = cur {
            if Some(id) == lca {
                break;
            }
            path.push(id);
            if id == self.stage {
                break;
            }
            cur = self.nodes.get(&id).and_then(|n| n.parent);
        }
        path
    }

    fn dispatch_path(&self, target: NodeId, bubbles: bool) -> Vec<NodeId> {
        let mut ancestors = Vec::new();
        let mut cur = self.nodes.get(&target).and_then(|n| n.parent);
        while let Some(id) = cur {
            ancestors.push(id);
            cur = self.nodes.get(&id).and_then(|n| n.parent);
        }
        let mut path = Vec::new();
        // Capture phase: root-first ancestors, excluding the target.
        path.extend(ancestors.iter().rev().copied());
        path.push(target);
        if bubbles {
            // Bubble phase: target-first ancestors.
            path.extend(ancestors);
        }
        path
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch(
        &mut self,
        kind: EventType,
        target: NodeId,
        related: Option<NodeId>,
        button: Option<MouseButton>,
        key_code: u32,
        char_code: u32,
        delta: i32,
        roll: bool,
    ) -> InputEvent {
        let path = if roll {
            self.roll_path(target, related)
        } else {
            self.dispatch_path(target, kind.bubbles())
        };
        let mut ev = InputEvent {
            kind,
            type_name: kind.type_name(),
            target,
            related,
            button,
            key_code,
            char_code,
            delta,
            bubbles: kind.bubbles(),
            cancelable: kind.cancelable(),
            default_prevented: false,
            path,
        };
        if ev.cancelable {
            if let Some(hook) = self.prevent_default_hook.as_mut() {
                if hook(&ev) {
                    ev.default_prevented = true;
                }
            }
        }
        self.event_log.push(ev.clone());
        ev
    }

    fn dispatch_mouse(&mut self, kind: EventType, target: NodeId, related: Option<NodeId>) {
        self.dispatch(kind, target, related, Some(MouseButton::Left), 0, 0, 0, false);
    }

    fn dispatch_roll(&mut self, kind: EventType, target: NodeId, related: Option<NodeId>) {
        self.dispatch(kind, target, related, Some(MouseButton::Left), 0, 0, 0, true);
    }
}

impl Default for FocusMouseHub {
    fn default() -> Self {
        Self::new()
    }
}

impl FocusMouseHub {
    // ------------------------------------------------------------------
    // Mouse input
    // ------------------------------------------------------------------

    /// Process a mouse move to global `(x, y)`.
    ///
    /// Event order mirrors the player: `mouseMove` on the new hover target
    /// first, then (on hover change) `mouseOut` + `rollOut` on the previous
    /// target and `mouseOver` + `rollOver` on the new target. Roll events
    /// still fire while the button is held (AVM2 drag behavior); the pressed
    /// object keeps mouse capture, so a later release outside it produces
    /// `releaseOutside`.
    pub fn mouse_move(&mut self, x: f64, y: f64) {
        let new_over = self.pick(x, y);
        let cur_over = self.hovered;
        let move_target = new_over.unwrap_or(self.stage);
        self.dispatch_mouse(EventType::MouseMove, move_target, None);
        if cur_over != new_over {
            if let Some(cur) = cur_over {
                self.dispatch_mouse(EventType::MouseOut, cur, new_over);
                self.dispatch_roll(EventType::RollOut, cur, new_over);
            }
            if let Some(new) = new_over {
                self.dispatch_mouse(EventType::MouseOver, new, cur_over);
                self.dispatch_roll(EventType::RollOver, new, cur_over);
            }
            self.hovered = new_over;
        }
    }

    /// Process a mouse button press at the current mouse position.
    pub fn mouse_down(&mut self, button: MouseButton) {
        if button == MouseButton::Left {
            // Double-click detection mirrors Ruffle: within 500 ms and 2 px
            // of the previous click the index increments, otherwise it resets
            // to 0. Odd indices produce `doubleClick`.
            let pos = self.mouse_pos;
            let index = match &self.last_click {
                None => 0,
                Some(lc)
                    if self.time_ms.saturating_sub(lc.time_ms) < 500
                        && (pos.x - lc.pos.x).powi(2) + (pos.y - lc.pos.y).powi(2) < 4.0 =>
                {
                    lc.index + 1
                }
                Some(_) => 0,
            };
            self.last_click = Some(ClickData {
                pos,
                time_ms: self.time_ms,
                index,
            });
            self.click_index = index;
            self.mouse_down = true;
        }
        let over = self.hovered;
        let target = over.unwrap_or(self.stage);
        self.dispatch(
            EventType::MouseDown,
            target,
            None,
            Some(button),
            0,
            0,
            0,
            false,
        );
        self.pressed.insert(button, target);
        if button == MouseButton::Left {
            self.update_focus_on_mouse_press(over);
        }
    }

    /// Process a mouse button release at the current mouse position.
    ///
    /// The host should call `mouse_move` first when the position changed.
    /// Release inside the pressed object produces `mouseUp` then `click` (or
    /// `doubleClick` on every second press when enabled); release outside
    /// produces `mouseUp` on the hovered object, `releaseOutside` on the
    /// pressed object, and a fresh `rollOver` on the hovered object.
    pub fn mouse_up(&mut self, button: MouseButton) {
        if button == MouseButton::Left {
            self.mouse_down = false;
        }
        let over = self.hovered;
        self.dispatch(
            EventType::MouseUp,
            over.unwrap_or(self.stage),
            None,
            Some(button),
            0,
            0,
            0,
            false,
        );
        let pressed = self.pressed.remove(&button);
        let released_inside = match (pressed, over) {
            (Some(down), Some(o)) => down == o,
            (None, None) => true,
            _ => false,
        };
        if released_inside {
            let down = pressed.unwrap_or(self.stage);
            if button == MouseButton::Left
                && self.click_index % 2 == 1
                && self.nodes.get(&down).is_some_and(|n| n.double_click_enabled)
            {
                self.dispatch(
                    EventType::DoubleClick,
                    down,
                    None,
                    Some(button),
                    0,
                    0,
                    0,
                    false,
                );
            } else {
                self.dispatch(
                    EventType::Click,
                    down,
                    None,
                    Some(button),
                    0,
                    0,
                    0,
                    false,
                );
            }
        } else {
            let down = pressed.unwrap_or(self.stage);
            self.dispatch(
                EventType::ReleaseOutside,
                down,
                None,
                Some(button),
                0,
                0,
                0,
                false,
            );
            if button == MouseButton::Left {
                // The newly hovered object is rolled over immediately.
                if let Some(over) = over {
                    self.dispatch_mouse(EventType::MouseOver, over, pressed);
                    self.dispatch_roll(EventType::RollOver, over, pressed);
                }
            }
        }
    }

    /// Process a mouse wheel tick at the current mouse position.
    pub fn mouse_wheel(&mut self, delta: i32) {
        let target = self.hovered.unwrap_or(self.stage);
        self.dispatch(
            EventType::MouseWheel,
            target,
            None,
            Some(MouseButton::Left),
            0,
            0,
            delta,
            false,
        );
    }

    // ------------------------------------------------------------------
    // Focus
    // ------------------------------------------------------------------

    fn is_focusable_by_mouse(&self, id: NodeId) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|n| n.visible && n.effective_tab_enabled())
    }

    /// Focus change initiated by a mouse press. Fires a cancelable
    /// `mouseFocusChange` first; if canceled, focus does not change. The new
    /// target is filtered by mouse-focusability afterwards (the notification
    /// still fires even when the related object is not focusable).
    pub fn set_focus_by_mouse(&mut self, new: Option<NodeId>) {
        let old = self.focus;
        if old == new {
            return;
        }
        let canceled = self
            .dispatch(
                EventType::MouseFocusChange,
                old.unwrap_or(self.stage),
                new,
                None,
                0,
                0,
                0,
                false,
            )
            .default_prevented;
        if canceled {
            return;
        }
        let new = new.filter(|&id| self.is_focusable_by_mouse(id));
        self.set_focus_internal(new);
    }

    /// Focus change initiated by the keyboard. Fires a cancelable
    /// `keyFocusChange` carrying the key code; if canceled, focus does not
    /// change. Focusing a TextField selects its full text (the
    /// `updateEditTextSelection` hook).
    pub fn set_focus_by_key(&mut self, new: Option<NodeId>, key_code: u32) {
        let old = self.focus;
        let canceled = self
            .dispatch(
                EventType::KeyFocusChange,
                old.unwrap_or(self.stage),
                new,
                None,
                key_code,
                0,
                0,
                false,
            )
            .default_prevented;
        if canceled {
            return;
        }
        self.set_focus_internal(new);
        if let Some(id) = new {
            if let Some(tf) = self.nodes.get_mut(&id).and_then(|n| n.text_field.as_mut()) {
                let len = tf.char_count();
                tf.selection_start = 0;
                tf.selection_end = len;
                tf.caret_index = len;
            }
        }
    }

    fn set_focus_internal(&mut self, new: Option<NodeId>) {
        let old = self.focus;
        if old == new {
            return;
        }
        self.focus = new;
        if let Some(old) = old {
            if let Some(n) = self.nodes.get_mut(&old) {
                n.focused = false;
            }
            self.dispatch(
                EventType::FocusOut,
                old,
                new,
                None,
                0,
                0,
                0,
                false,
            );
        }
        if let Some(new) = new {
            if let Some(n) = self.nodes.get_mut(&new) {
                n.focused = true;
            }
            self.dispatch(
                EventType::FocusIn,
                new,
                old,
                None,
                0,
                0,
                0,
                false,
            );
        }
    }

    /// Focus assignment performed by a left-button press on `over`.
    /// Pressing the stage (or empty space) clears mouse-focusable focus.
    fn update_focus_on_mouse_press(&mut self, over: Option<NodeId>) {
        let pressed = over.filter(|&id| id != self.stage);
        if pressed.is_some() {
            // AVM2 objects fire focus-change notifications even when the
            // related object turns out not to be mouse-focusable.
            self.set_focus_by_mouse(pressed);
        } else if self.focus.is_some_and(|id| self.is_focusable_by_mouse(id)) {
            self.set_focus_by_mouse(None);
        }
    }

    /// Compute the tab order. Depth-first tree order is used as the base;
    /// if any node carries a `tabIndex`, only `tabIndex`-bearing nodes are
    /// kept and they are stably sorted by index; otherwise nodes are sorted
    /// by their bounds position (top, then left).
    pub fn tab_order(&self) -> Vec<NodeId> {
        let mut objects: Vec<NodeId> = Vec::new();
        let mut custom = false;
        self.fill_tab_order(self.stage, &mut objects, &mut custom);
        if custom {
            objects.sort_by_key(|&id| self.nodes[&id].tab_index.unwrap_or(0));
        } else {
            objects.sort_by(|&a, &b| {
                let ra = self.nodes[&a].bounds;
                let rb = self.nodes[&b].bounds;
                (ra.y, ra.x)
                    .partial_cmp(&(rb.y, rb.x))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
        objects
    }

    fn fill_tab_order(&self, id: NodeId, objects: &mut Vec<NodeId>, custom: &mut bool) {
        let Some(node) = self.nodes.get(&id) else {
            return;
        };
        let has_tab_index = node.tab_index.is_some();
        // The stage itself is not a tab stop.
        let tabbable = node.visible && node.effective_tab_enabled() && id != self.stage;
        if tabbable {
            if has_tab_index && !*custom {
                *custom = true;
                objects.retain(|&o| self.nodes[&o].tab_index.is_some());
            }
            if has_tab_index || !*custom {
                objects.push(id);
            }
        }
        for &child in &node.children {
            self.fill_tab_order(child, objects, custom);
        }
    }

    /// Move focus to the next (or previous, when `reverse`) tab stop,
    /// wrapping around. Uses `keyFocusChange` with the TAB key code.
    pub fn cycle(&mut self, reverse: bool) {
        let order = self.tab_order();
        if order.is_empty() {
            return;
        }
        let iter: Vec<NodeId> = if reverse {
            order.iter().rev().copied().collect()
        } else {
            order
        };
        let first = iter[0];
        let next = match self.focus.and_then(|f| iter.iter().position(|&o| o == f)) {
            Some(pos) => iter.get(pos + 1).copied().unwrap_or(first),
            None => first,
        };
        self.set_focus_by_key(Some(next), key_code::TAB);
    }

    // ------------------------------------------------------------------
    // Keyboard input and TextField hooks
    // ------------------------------------------------------------------

    /// Process a key press. The event targets the focused object (the stage
    /// when nothing is focused) and bubbles. `keyDown` is cancelable;
    /// preventing it suppresses the default TextField text insertion.
    /// Returns whether the event was canceled.
    pub fn key_down(&mut self, key_code: u32, char_code: u32) -> bool {
        let target = self.focus.unwrap_or(self.stage);
        let prevented = self
            .dispatch(
                EventType::KeyDown,
                target,
                None,
                None,
                key_code,
                char_code,
                0,
                false,
            )
            .default_prevented;
        if !prevented && char_code != 0 {
            if let Some(id) = self.focus {
                let editable = self
                    .nodes
                    .get(&id)
                    .and_then(|n| n.text_field.as_ref())
                    .is_some_and(|tf| tf.editable);
                if editable {
                    if let Some(ch) = char::from_u32(char_code) {
                        if let Some(tf) =
                            self.nodes.get_mut(&id).and_then(|n| n.text_field.as_mut())
                        {
                            tf.insert_text(&ch.to_string());
                        }
                    }
                }
            }
        }
        prevented
    }

    /// Process a key release (non-cancelable, bubbles from the focused object).
    pub fn key_up(&mut self, key_code: u32, char_code: u32) {
        let target = self.focus.unwrap_or(self.stage);
        self.dispatch(
            EventType::KeyUp,
            target,
            None,
            None,
            key_code,
            char_code,
            0,
            false,
        );
    }

    /// Clamped TextField selection setter (host hook for mouse caret
    /// placement / programmatic selection).
    pub fn set_text_selection(&mut self, id: NodeId, start: usize, end: usize) -> bool {
        let Some(tf) = self.nodes.get_mut(&id).and_then(|n| n.text_field.as_mut()) else {
            return false;
        };
        tf.set_selection(start, end);
        true
    }

    pub fn text_selection(&self, id: NodeId) -> Option<(usize, usize)> {
        self.nodes
            .get(&id)
            .and_then(|n| n.text_field.as_ref())
            .map(|tf| (tf.selection_start, tf.selection_end))
    }

    pub fn text_field_text(&self, id: NodeId) -> Option<String> {
        self.nodes
            .get(&id)
            .and_then(|n| n.text_field.as_ref())
            .map(|tf| tf.text.clone())
    }

    pub fn set_text_field_text(&mut self, id: NodeId, text: &str) -> bool {
        let Some(tf) = self.nodes.get_mut(&id).and_then(|n| n.text_field.as_mut()) else {
            return false;
        };
        tf.text = text.to_string();
        tf.selection_start = 0;
        tf.selection_end = 0;
        tf.caret_index = 0;
        true
    }

    pub fn set_text_field_editable(&mut self, id: NodeId, editable: bool) -> bool {
        let Some(tf) = self.nodes.get_mut(&id).and_then(|n| n.text_field.as_mut()) else {
            return false;
        };
        tf.editable = editable;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect::new(x, y, w, h)
    }

    /// stage > container(0,0,200,200) > [a(10,10,50,50) bottom, b(100,100,50,50) top]
    fn scene() -> (FocusMouseHub, NodeId, NodeId, NodeId) {
        let mut hub = FocusMouseHub::new();
        let stage = hub.stage();
        let container = hub.add_node(NodeKind::Container, "container", rect(0.0, 0.0, 200.0, 200.0));
        let a = hub.add_node(NodeKind::Button, "a", rect(10.0, 10.0, 50.0, 50.0));
        let b = hub.add_node(NodeKind::Button, "b", rect(100.0, 100.0, 50.0, 50.0));
        hub.add_child(stage, container).unwrap();
        hub.add_child(container, a).unwrap();
        hub.add_child(container, b).unwrap();
        (hub, container, a, b)
    }

    fn kinds(hub: &FocusMouseHub) -> Vec<EventType> {
        hub.events().iter().map(|e| e.kind).collect()
    }

    fn count_kind(hub: &FocusMouseHub, kind: EventType) -> usize {
        hub.events().iter().filter(|e| e.kind == kind).count()
    }

    // ------------------------------------------------------------------
    // Hit picking
    // ------------------------------------------------------------------

    #[test]
    fn pick_topmost_reverse_order() {
        let mut hub = FocusMouseHub::new();
        let stage = hub.stage();
        let c = hub.add_node(NodeKind::Container, "c", rect(0.0, 0.0, 300.0, 300.0));
        let bottom = hub.add_node(NodeKind::Button, "bottom", rect(0.0, 0.0, 100.0, 100.0));
        let top = hub.add_node(NodeKind::Button, "top", rect(50.0, 50.0, 100.0, 100.0));
        hub.add_child(stage, c).unwrap();
        hub.add_child(c, bottom).unwrap();
        hub.add_child(c, top).unwrap();
        assert_eq!(hub.pick(60.0, 60.0), Some(top));
        assert_eq!(hub.pick(10.0, 10.0), Some(bottom));
    }

    #[test]
    fn pick_skips_invisible() {
        let (mut hub, container, a, _b) = scene();
        hub.set_visible(a, false);
        assert_eq!(hub.pick(20.0, 20.0), Some(container));
    }

    #[test]
    fn pick_mouse_enabled_false_propagates_to_parent() {
        let (mut hub, container, a, _b) = scene();
        hub.set_mouse_enabled(a, false);
        assert_eq!(hub.pick(20.0, 20.0), Some(container));
    }

    #[test]
    fn pick_mouse_children_false_absorbs_to_parent() {
        let (mut hub, container, _a, _b) = scene();
        hub.set_mouse_children(container, false);
        assert_eq!(hub.pick(20.0, 20.0), Some(container));
        assert_eq!(hub.pick(110.0, 110.0), Some(container));
    }

    #[test]
    fn pick_mouse_children_false_and_disabled_propagates_to_stage_none() {
        let (mut hub, container, _a, _b) = scene();
        hub.set_mouse_children(container, false);
        hub.set_mouse_enabled(container, false);
        assert_eq!(hub.pick(20.0, 20.0), None);
    }

    #[test]
    fn pick_noninteractive_shape_hits_parent() {
        let (mut hub, container, _a, _b) = scene();
        let stage = hub.stage();
        let shape = hub.add_node(NodeKind::Shape, "shape", rect(120.0, 10.0, 50.0, 50.0));
        hub.add_child(container, shape).unwrap();
        let _ = stage;
        assert_eq!(hub.pick(130.0, 20.0), Some(container));
    }

    #[test]
    fn pick_shape_with_disabled_parent_propagates() {
        let (mut hub, container, _a, _b) = scene();
        let shape = hub.add_node(NodeKind::Shape, "shape", rect(120.0, 10.0, 50.0, 50.0));
        hub.add_child(container, shape).unwrap();
        hub.set_mouse_enabled(container, false);
        assert_eq!(hub.pick(130.0, 20.0), None);
    }

    #[test]
    fn pick_direct_hit_beats_earlier_propagation() {
        let mut hub = FocusMouseHub::new();
        let stage = hub.stage();
        let c = hub.add_node(NodeKind::Container, "c", rect(0.0, 0.0, 200.0, 200.0));
        let bottom = hub.add_node(NodeKind::Button, "bottom", rect(0.0, 0.0, 100.0, 100.0));
        let top = hub.add_node(NodeKind::Button, "top", rect(0.0, 0.0, 100.0, 100.0));
        hub.add_child(stage, c).unwrap();
        hub.add_child(c, bottom).unwrap();
        hub.add_child(c, top).unwrap();
        // The topmost button propagates; the lower direct hit must win.
        hub.set_mouse_enabled(top, false);
        assert_eq!(hub.pick(50.0, 50.0), Some(bottom));
    }

    #[test]
    fn pick_mask_child_skipped() {
        let (mut hub, container, a, _b) = scene();
        let mask = hub.add_node(NodeKind::Shape, "mask", rect(10.0, 10.0, 50.0, 50.0));
        hub.add_child(container, mask).unwrap();
        hub.set_mask_flags(mask, true, false);
        assert_eq!(hub.pick(20.0, 20.0), Some(a));
    }

    #[test]
    fn pick_maskee_skipped() {
        let (mut hub, container, a, _b) = scene();
        hub.set_mask_flags(a, false, true);
        assert_eq!(hub.pick(20.0, 20.0), Some(container));
    }

    #[test]
    fn pick_empty_area_returns_none_for_stage() {
        let (mut hub, _container, _a, _b) = scene();
        assert_eq!(hub.pick(500.0, 500.0), None);
    }

    #[test]
    fn pick_deep_nested_child() {
        let (mut hub, container, _a, _b) = scene();
        let sub = hub.add_node(NodeKind::Container, "sub", rect(0.0, 0.0, 200.0, 200.0));
        let deep = hub.add_node(NodeKind::Button, "deep", rect(30.0, 30.0, 20.0, 20.0));
        hub.add_child(container, sub).unwrap();
        hub.add_child(sub, deep).unwrap();
        assert_eq!(hub.pick(35.0, 35.0), Some(deep));
    }

    #[test]
    fn detached_node_not_picked() {
        let (mut hub, container, a, _b) = scene();
        hub.detach(a);
        assert_eq!(hub.pick(20.0, 20.0), Some(container));
    }

    #[test]
    fn add_child_rejects_cycles() {
        let (mut hub, container, a, _b) = scene();
        assert_eq!(hub.add_child(a, container), Err(HubError::WouldCreateCycle(container)));
        assert_eq!(hub.add_child(container, hub.stage()), Err(HubError::WouldCreateCycle(hub.stage())));
    }

    // ------------------------------------------------------------------
    // Mouse event sequences
    // ------------------------------------------------------------------

    #[test]
    fn mouse_move_enters_generates_move_over_rollover() {
        let (mut hub, container, a, _b) = scene();
        hub.mouse_move(20.0, 20.0);
        assert_eq!(kinds(&hub), vec![EventType::MouseMove, EventType::MouseOver, EventType::RollOver]);
        assert_eq!(hub.events()[0].target, a);
        assert_eq!(hub.events()[1].related, None);
        assert_eq!(hub.events()[2].path, vec![a, container, hub.stage()]);
        assert!(!hub.events()[2].bubbles);
    }

    #[test]
    fn mouse_move_between_targets_generates_out_over_sequence() {
        let (mut hub, _container, a, b) = scene();
        hub.mouse_move(20.0, 20.0);
        hub.drain_events();
        hub.mouse_move(110.0, 110.0);
        assert_eq!(
            kinds(&hub),
            vec![
                EventType::MouseMove,
                EventType::MouseOut,
                EventType::RollOut,
                EventType::MouseOver,
                EventType::RollOver,
            ]
        );
        assert_eq!(hub.events()[1].target, a);
        assert_eq!(hub.events()[1].related, Some(b));
        // rollOut does not bubble: its path stops at the LCA (the container).
        assert_eq!(hub.events()[2].path, vec![a]);
        assert_eq!(hub.events()[3].related, Some(a));
        assert_eq!(hub.hovered(), Some(b));
    }

    #[test]
    fn roll_out_path_stops_at_lowest_common_ancestor() {
        let (mut hub, container, _a, _b) = scene();
        let sub = hub.add_node(NodeKind::Container, "sub", rect(0.0, 0.0, 200.0, 200.0));
        let deep = hub.add_node(NodeKind::Button, "deep", rect(30.0, 30.0, 20.0, 20.0));
        let other = hub.add_node(NodeKind::Button, "other", rect(150.0, 150.0, 20.0, 20.0));
        hub.add_child(container, sub).unwrap();
        hub.add_child(sub, deep).unwrap();
        hub.add_child(container, other).unwrap();
        hub.mouse_move(35.0, 35.0);
        assert_eq!(hub.hovered(), Some(deep));
        hub.drain_events();
        hub.mouse_move(155.0, 155.0);
        let roll_out = hub.events().iter().find(|e| e.kind == EventType::RollOut).unwrap();
        assert_eq!(roll_out.target, deep);
        assert_eq!(roll_out.path, vec![deep, sub]);
    }

    #[test]
    fn mouse_move_without_hover_change_only_move() {
        let (mut hub, _container, _a, _b) = scene();
        hub.mouse_move(20.0, 20.0);
        hub.drain_events();
        hub.mouse_move(25.0, 25.0);
        assert_eq!(kinds(&hub), vec![EventType::MouseMove]);
    }

    #[test]
    fn mouse_down_targets_hovered_and_captures() {
        let (mut hub, _container, a, _b) = scene();
        hub.mouse_move(20.0, 20.0);
        hub.drain_events();
        hub.mouse_down(MouseButton::Left);
        assert_eq!(hub.events()[0].kind, EventType::MouseDown);
        assert_eq!(hub.events()[0].target, a);
        assert_eq!(hub.events()[0].button, Some(MouseButton::Left));
        assert_eq!(hub.pressed(MouseButton::Left), Some(a));
        assert_eq!(hub.captured(), Some(a));
    }

    #[test]
    fn mouse_down_on_empty_targets_stage() {
        let (mut hub, _container, _a, _b) = scene();
        hub.mouse_down(MouseButton::Left);
        assert_eq!(hub.events()[0].kind, EventType::MouseDown);
        assert_eq!(hub.events()[0].target, hub.stage());
        assert_eq!(hub.pressed(MouseButton::Left), Some(hub.stage()));
    }

    #[test]
    fn mouse_up_inside_generates_up_then_click() {
        let (mut hub, _container, a, _b) = scene();
        hub.mouse_move(20.0, 20.0);
        hub.mouse_down(MouseButton::Left);
        hub.drain_events();
        hub.mouse_up(MouseButton::Left);
        assert_eq!(kinds(&hub), vec![EventType::MouseUp, EventType::Click]);
        assert_eq!(hub.events()[0].target, a);
        assert_eq!(hub.events()[1].target, a);
        assert_eq!(hub.captured(), None);
    }

    #[test]
    fn mouse_up_outside_generates_release_outside_and_rollover() {
        let (mut hub, _container, a, b) = scene();
        hub.mouse_move(20.0, 20.0);
        hub.mouse_down(MouseButton::Left);
        hub.mouse_move(110.0, 110.0);
        hub.drain_events();
        hub.mouse_up(MouseButton::Left);
        assert_eq!(
            kinds(&hub),
            vec![
                EventType::MouseUp,
                EventType::ReleaseOutside,
                EventType::MouseOver,
                EventType::RollOver,
            ]
        );
        assert_eq!(hub.events()[0].target, b);
        assert_eq!(hub.events()[1].target, a);
        assert_eq!(count_kind(&hub, EventType::Click), 0);
    }

    #[test]
    fn double_click_on_rapid_second_click() {
        let (mut hub, _container, _a, _b) = scene();
        hub.mouse_move(20.0, 20.0);
        hub.set_time_ms(1000);
        hub.mouse_down(MouseButton::Left);
        hub.mouse_up(MouseButton::Left);
        hub.set_time_ms(1200);
        hub.mouse_down(MouseButton::Left);
        hub.mouse_up(MouseButton::Left);
        let clicks: Vec<EventType> = hub
            .events()
            .iter()
            .filter(|e| matches!(e.kind, EventType::Click | EventType::DoubleClick))
            .map(|e| e.kind)
            .collect();
        assert_eq!(clicks, vec![EventType::Click, EventType::DoubleClick]);
        assert_eq!(hub.click_index(), 1);
    }

    #[test]
    fn double_click_expires_after_time_window() {
        let (mut hub, _container, _a, _b) = scene();
        hub.mouse_move(20.0, 20.0);
        hub.set_time_ms(1000);
        hub.mouse_down(MouseButton::Left);
        hub.mouse_up(MouseButton::Left);
        hub.set_time_ms(1600); // 600 ms later: outside the 500 ms window
        hub.mouse_down(MouseButton::Left);
        hub.mouse_up(MouseButton::Left);
        let clicks: Vec<EventType> = hub
            .events()
            .iter()
            .filter(|e| matches!(e.kind, EventType::Click | EventType::DoubleClick))
            .map(|e| e.kind)
            .collect();
        assert_eq!(clicks, vec![EventType::Click, EventType::Click]);
    }

    #[test]
    fn double_click_disabled_gives_click() {
        let (mut hub, _container, a, _b) = scene();
        hub.set_double_click_enabled(a, false);
        hub.mouse_move(20.0, 20.0);
        hub.set_time_ms(1000);
        hub.mouse_down(MouseButton::Left);
        hub.mouse_up(MouseButton::Left);
        hub.set_time_ms(1100);
        hub.mouse_down(MouseButton::Left);
        hub.mouse_up(MouseButton::Left);
        assert_eq!(count_kind(&hub, EventType::DoubleClick), 0);
        assert_eq!(count_kind(&hub, EventType::Click), 2);
    }

    #[test]
    fn right_button_click_has_no_double_click() {
        let (mut hub, _container, a, _b) = scene();
        hub.mouse_move(20.0, 20.0);
        hub.mouse_down(MouseButton::Right);
        hub.mouse_up(MouseButton::Right);
        let down = hub.events().iter().find(|e| e.kind == EventType::MouseDown).unwrap();
        assert_eq!(down.button, Some(MouseButton::Right));
        let click = hub.events().iter().find(|e| e.kind == EventType::Click).unwrap();
        assert_eq!(click.target, a);
        assert_eq!(click.button, Some(MouseButton::Right));
        assert_eq!(count_kind(&hub, EventType::DoubleClick), 0);
    }

    #[test]
    fn drag_capture_release_outside_to_pressed_object() {
        let (mut hub, _container, a, _b) = scene();
        hub.mouse_move(20.0, 20.0);
        hub.mouse_down(MouseButton::Left);
        hub.mouse_move(500.0, 500.0);
        assert_eq!(hub.hovered(), None);
        assert_eq!(hub.captured(), Some(a));
        hub.drain_events();
        hub.mouse_up(MouseButton::Left);
        let up = hub.events().iter().find(|e| e.kind == EventType::MouseUp).unwrap();
        assert_eq!(up.target, hub.stage());
        let ro = hub.events().iter().find(|e| e.kind == EventType::ReleaseOutside).unwrap();
        assert_eq!(ro.target, a);
    }

    #[test]
    fn hover_roll_events_while_dragging() {
        let (mut hub, _container, a, b) = scene();
        hub.mouse_move(20.0, 20.0);
        hub.mouse_down(MouseButton::Left);
        hub.drain_events();
        hub.mouse_move(110.0, 110.0);
        assert!(hub.events().iter().any(|e| e.kind == EventType::RollOut && e.target == a));
        assert!(hub.events().iter().any(|e| e.kind == EventType::RollOver && e.target == b));
    }

    #[test]
    fn mouse_wheel_targets_hovered_with_delta() {
        let (mut hub, _container, a, _b) = scene();
        hub.mouse_move(20.0, 20.0);
        hub.drain_events();
        hub.mouse_wheel(3);
        assert_eq!(kinds(&hub), vec![EventType::MouseWheel]);
        assert_eq!(hub.events()[0].target, a);
        assert_eq!(hub.events()[0].delta, 3);
    }

    // ------------------------------------------------------------------
    // Focus
    // ------------------------------------------------------------------

    #[test]
    fn mouse_press_focuses_button_and_fires_events() {
        let (mut hub, _container, a, _b) = scene();
        hub.mouse_move(20.0, 20.0);
        hub.drain_events();
        hub.mouse_down(MouseButton::Left);
        assert_eq!(hub.focus(), Some(a));
        assert!(hub.node(a).unwrap().focused);
        assert_eq!(
            kinds(&hub),
            vec![EventType::MouseDown, EventType::MouseFocusChange, EventType::FocusIn]
        );
        let mfc = &hub.events()[1];
        assert_eq!(mfc.target, hub.stage()); // no previous focus: stage is the target
        assert_eq!(mfc.related, Some(a));
        assert!(mfc.cancelable);
        assert_eq!(hub.events()[2].target, a);
    }

    #[test]
    fn mouse_focus_change_cancelable_blocks_focus() {
        let (mut hub, _container, _a, _b) = scene();
        hub.set_prevent_default_hook(Some(|ev: &InputEvent| ev.kind == EventType::MouseFocusChange));
        hub.mouse_move(20.0, 20.0);
        hub.mouse_down(MouseButton::Left);
        assert_eq!(hub.focus(), None);
        let mfc = hub.events().iter().find(|e| e.kind == EventType::MouseFocusChange).unwrap();
        assert!(mfc.default_prevented);
        assert_eq!(count_kind(&hub, EventType::FocusIn), 0);
    }

    #[test]
    fn key_focus_change_carries_key_code() {
        let (mut hub, _container, a, _b) = scene();
        hub.set_focus_by_key(Some(a), key_code::TAB);
        assert_eq!(hub.focus(), Some(a));
        let kfc = hub.events().iter().find(|e| e.kind == EventType::KeyFocusChange).unwrap();
        assert_eq!(kfc.related, Some(a));
        assert_eq!(kfc.key_code, key_code::TAB);
        assert!(kfc.cancelable);
    }

    #[test]
    fn key_focus_change_cancelable_blocks_focus() {
        let (mut hub, _container, a, _b) = scene();
        hub.set_prevent_default_hook(Some(|ev: &InputEvent| ev.kind == EventType::KeyFocusChange));
        hub.set_focus_by_key(Some(a), key_code::TAB);
        assert_eq!(hub.focus(), None);
        let kfc = hub.events().iter().find(|e| e.kind == EventType::KeyFocusChange).unwrap();
        assert!(kfc.default_prevented);
    }

    #[test]
    fn focus_in_out_events_carry_related_and_flags() {
        let (mut hub, _container, a, b) = scene();
        hub.set_focus_by_key(Some(a), key_code::TAB);
        hub.drain_events();
        hub.set_focus_by_key(Some(b), key_code::ENTER);
        assert_eq!(
            kinds(&hub),
            vec![EventType::KeyFocusChange, EventType::FocusOut, EventType::FocusIn]
        );
        let out = &hub.events()[1];
        assert_eq!(out.target, a);
        assert_eq!(out.related, Some(b));
        assert!(!out.cancelable);
        let inn = &hub.events()[2];
        assert_eq!(inn.target, b);
        assert_eq!(inn.related, Some(a));
        assert!(!hub.node(a).unwrap().focused);
        assert!(hub.node(b).unwrap().focused);
    }

    #[test]
    fn focus_clear_fires_focus_out() {
        let (mut hub, _container, a, _b) = scene();
        hub.set_focus_by_key(Some(a), key_code::TAB);
        hub.drain_events();
        hub.set_focus_by_key(None, key_code::TAB);
        assert_eq!(hub.focus(), None);
        assert_eq!(kinds(&hub), vec![EventType::KeyFocusChange, EventType::FocusOut]);
        assert_eq!(hub.events()[1].target, a);
        assert_eq!(hub.events()[1].related, None);
        assert!(!hub.node(a).unwrap().focused);
    }

    #[test]
    fn mouse_focus_filter_skips_unfocusable_but_notifies() {
        let (mut hub, container, _a, _b) = scene();
        // A plain container is not mouse-focusable by default.
        hub.set_focus_by_mouse(Some(container));
        assert_eq!(hub.focus(), None);
        let mfc = hub.events().iter().find(|e| e.kind == EventType::MouseFocusChange).unwrap();
        assert_eq!(mfc.related, Some(container));
        assert_eq!(count_kind(&hub, EventType::FocusIn), 0);
    }

    #[test]
    fn pressing_empty_space_clears_mouse_focus() {
        let (mut hub, _container, a, _b) = scene();
        hub.set_focus_by_key(Some(a), key_code::TAB);
        hub.drain_events();
        hub.mouse_move(500.0, 500.0);
        hub.mouse_down(MouseButton::Left);
        assert_eq!(hub.focus(), None);
        assert!(hub.events().iter().any(|e| e.kind == EventType::FocusOut && e.target == a));
    }

    #[test]
    fn tab_order_automatic_spatial() {
        let (mut hub, container, a, b) = scene();
        let c = hub.add_node(NodeKind::TextField, "c", rect(10.0, 50.0, 50.0, 20.0));
        hub.add_child(container, c).unwrap();
        assert_eq!(hub.tab_order(), vec![a, c, b]);
    }

    #[test]
    fn tab_order_custom_tab_index_filters_and_sorts() {
        let (mut hub, container, a, b) = scene();
        let c = hub.add_node(NodeKind::TextField, "c", rect(10.0, 50.0, 50.0, 20.0));
        hub.add_child(container, c).unwrap();
        hub.set_tab_index(a, Some(2));
        hub.set_tab_index(b, Some(1));
        // Only tabIndex-bearing nodes remain, sorted by index.
        assert_eq!(hub.tab_order(), vec![b, a]);
    }

    #[test]
    fn tab_order_duplicate_indices_keep_tree_order() {
        let (mut hub, _container, a, b) = scene();
        hub.set_tab_index(a, Some(1));
        hub.set_tab_index(b, Some(1));
        assert_eq!(hub.tab_order(), vec![a, b]);
    }

    #[test]
    fn cycle_forward_and_wrap() {
        let (mut hub, _container, a, b) = scene();
        assert_eq!(hub.tab_order(), vec![a, b]);
        hub.cycle(false);
        assert_eq!(hub.focus(), Some(a));
        hub.cycle(false);
        assert_eq!(hub.focus(), Some(b));
        hub.cycle(false); // wraps around
        assert_eq!(hub.focus(), Some(a));
    }

    #[test]
    fn cycle_reverse_from_first_goes_last() {
        let (mut hub, _container, a, b) = scene();
        hub.set_focus_by_key(Some(a), key_code::TAB);
        hub.cycle(true);
        assert_eq!(hub.focus(), Some(b));
        hub.cycle(true);
        assert_eq!(hub.focus(), Some(a));
    }

    // ------------------------------------------------------------------
    // Keyboard and TextField hooks
    // ------------------------------------------------------------------

    #[test]
    fn key_down_targets_focus_with_capture_and_bubble_path() {
        let (mut hub, container, _a, _b) = scene();
        let sub = hub.add_node(NodeKind::Container, "sub", rect(0.0, 0.0, 200.0, 200.0));
        let deep = hub.add_node(NodeKind::Button, "deep", rect(30.0, 30.0, 20.0, 20.0));
        hub.add_child(container, sub).unwrap();
        hub.add_child(sub, deep).unwrap();
        hub.set_focus_by_key(Some(deep), key_code::TAB);
        hub.drain_events();
        let prevented = hub.key_down(key_code::ENTER, 13);
        assert!(!prevented);
        let ev = hub.events().last().unwrap();
        assert_eq!(ev.kind, EventType::KeyDown);
        assert_eq!(ev.target, deep);
        assert_eq!(ev.path, vec![hub.stage(), container, sub, deep, sub, container, hub.stage()]);
        assert!(ev.bubbles);
        assert!(ev.cancelable);
    }

    #[test]
    fn key_down_without_focus_targets_stage() {
        let (mut hub, _container, _a, _b) = scene();
        hub.key_down(key_code::ENTER, 13);
        let ev = hub.events().last().unwrap();
        assert_eq!(ev.kind, EventType::KeyDown);
        assert_eq!(ev.target, hub.stage());
        assert_eq!(ev.path, vec![hub.stage()]);
    }

    #[test]
    fn key_up_bubbles_from_focus() {
        let (mut hub, container, a, _b) = scene();
        hub.set_focus_by_key(Some(a), key_code::TAB);
        hub.drain_events();
        hub.key_up(key_code::ENTER, 13);
        let ev = hub.events().last().unwrap();
        assert_eq!(ev.kind, EventType::KeyUp);
        assert_eq!(ev.target, a);
        assert_eq!(ev.path, vec![hub.stage(), container, a, container, hub.stage()]);
        assert!(!ev.cancelable);
    }

    #[test]
    fn key_down_prevent_default_blocks_text_input() {
        let (mut hub, container, _a, _b) = scene();
        let tf = hub.add_node(NodeKind::TextField, "tf", rect(10.0, 10.0, 100.0, 20.0));
        hub.add_child(container, tf).unwrap();
        hub.set_text_field_text(tf, "hi");
        hub.set_focus_by_key(Some(tf), key_code::TAB);
        hub.drain_events();
        hub.set_prevent_default_hook(Some(|ev: &InputEvent| ev.kind == EventType::KeyDown));
        let prevented = hub.key_down(97, 97); // 'a'
        assert!(prevented);
        assert_eq!(hub.text_field_text(tf).as_deref(), Some("hi"));
    }

    #[test]
    fn text_field_focus_by_key_selects_all() {
        let (mut hub, container, _a, _b) = scene();
        let tf = hub.add_node(NodeKind::TextField, "tf", rect(10.0, 10.0, 100.0, 20.0));
        hub.add_child(container, tf).unwrap();
        hub.set_text_field_text(tf, "hello");
        hub.set_focus_by_key(Some(tf), key_code::TAB);
        assert_eq!(hub.text_selection(tf), Some((0, 5)));
    }

    #[test]
    fn text_field_insert_replaces_selection() {
        let (mut hub, container, _a, _b) = scene();
        let tf = hub.add_node(NodeKind::TextField, "tf", rect(10.0, 10.0, 100.0, 20.0));
        hub.add_child(container, tf).unwrap();
        hub.set_text_field_text(tf, "hello");
        hub.set_focus_by_key(Some(tf), key_code::TAB);
        hub.set_text_selection(tf, 1, 4);
        let prevented = hub.key_down(88, 88); // 'X'
        assert!(!prevented);
        // Selection (1,4) replaces "ell", leaving "h" + "X" + "o".
        assert_eq!(hub.text_field_text(tf).as_deref(), Some("hXo"));
        assert_eq!(hub.text_selection(tf), Some((2, 2)));
    }

    #[test]
    fn text_field_selection_clamped_and_swapped() {
        let (mut hub, container, _a, _b) = scene();
        let tf = hub.add_node(NodeKind::TextField, "tf", rect(10.0, 10.0, 100.0, 20.0));
        hub.add_child(container, tf).unwrap();
        hub.set_text_field_text(tf, "hello");
        assert!(hub.set_text_selection(tf, 2, 100));
        assert_eq!(hub.text_selection(tf), Some((2, 5)));
        assert!(hub.set_text_selection(tf, 4, 1));
        assert_eq!(hub.text_selection(tf), Some((1, 4)));
    }

    #[test]
    fn non_editable_text_field_ignores_text_input() {
        let (mut hub, container, _a, _b) = scene();
        let tf = hub.add_node(NodeKind::TextField, "tf", rect(10.0, 10.0, 100.0, 20.0));
        hub.add_child(container, tf).unwrap();
        hub.set_text_field_text(tf, "hi");
        hub.set_text_field_editable(tf, false);
        hub.set_focus_by_key(Some(tf), key_code::TAB);
        let prevented = hub.key_down(97, 97);
        assert!(!prevented);
        assert_eq!(hub.text_field_text(tf).as_deref(), Some("hi"));
    }
}
