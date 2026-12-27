//! Clean-room, std-only CPU model of Flash's event system
//! (`flash.events.Event`, `EventDispatcher`, `MouseEvent`,
//! `KeyboardEvent`, `FocusEvent`, `TextEvent`, `ProgressEvent`,
//! `IOErrorEvent`, `ErrorEvent`, `TimerEvent`) for later AVM2
//! integration and unit tests.
//!
//! Behaviour follows the Flash Player event model:
//! * Phases: `CAPTURING_PHASE = 1`, `AT_TARGET = 2`,
//!   `BUBBLING_PHASE = 3`.
//! * Capture listeners fire root -> target's parent; at the
//!   target, capture and non-capture listeners both fire in
//!   priority (descending) then registration order; bubble
//!   listeners fire parent -> root.
//! * `stopPropagation` finishes the current node's listeners
//!   and stops traversal; `stopImmediatePropagation` stops
//!   everything at once. `preventDefault` only applies to
//!   cancelable events; `dispatchEvent` returns `false` when a
//!   cancelable event was default-prevented.
//! * `useWeakReference` is stored as a flag; weak-reference GC
//!   semantics are not simulated in the CPU model (weak
//!   listeners still fire).
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_events.rs`.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Phases and constants
// ---------------------------------------------------------------------------

pub mod EventPhase {
    pub const CAPTURING_PHASE: u16 = 1;
    pub const AT_TARGET: u16 = 2;
    pub const BUBBLING_PHASE: u16 = 3;
}

pub mod event {
    pub const ADDED: &str = "added";
    pub const REMOVED: &str = "removed";
    pub const CHANGE: &str = "change";
    pub const COMPLETE: &str = "complete";
    pub const OPEN: &str = "open";
    pub const CLOSE: &str = "close";
    pub const CONNECT: &str = "connect";
    pub const SELECT: &str = "select";
    pub const ACTIVATION: &str = "activation";
    pub const DEACTIVATION: &str = "deactivation";
    pub const SCROLL: &str = "scroll";
    pub const ENTER_FRAME: &str = "enterFrame";
    pub const RENDER: &str = "render";
    pub const EXITING: &str = "exiting";
    pub const FONT_LOAD_ERROR: &str = "fontLoadError";
    pub const FONT_LOADED: &str = "fontLoaded";
    pub const RESIZE: &str = "resize";
}

pub mod mouse_event {
    pub const MOUSE_DOWN: &str = "mouseDown";
    pub const MOUSE_UP: &str = "mouseUp";
    pub const MOUSE_MOVE: &str = "mouseMove";
    pub const MOUSE_OVER: &str = "mouseOver";
    pub const MOUSE_OUT: &str = "mouseOut";
    pub const ROLL_OVER: &str = "rollOver";
    pub const ROLL_OUT: &str = "rollOut";
    pub const CLICK: &str = "click";
    pub const DOUBLE_CLICK: &str = "doubleClick";
    pub const RIGHT_CLICK: &str = "rightClick";
    pub const RIGHT_MOUSE_DOWN: &str = "rightMouseDown";
    pub const RIGHT_MOUSE_UP: &str = "rightMouseUp";
    pub const MIDDLE_CLICK: &str = "middleClick";
    pub const MIDDLE_MOUSE_DOWN: &str = "middleMouseDown";
    pub const MIDDLE_MOUSE_UP: &str = "middleMouseUp";
    pub const MOUSE_WHEEL: &str = "mouseWheel";
}

pub mod keyboard_event {
    pub const KEY_DOWN: &str = "keyDown";
    pub const KEY_UP: &str = "keyUp";
}

pub mod focus_event {
    pub const FOCUS_IN: &str = "focusIn";
    pub const FOCUS_OUT: &str = "focusOut";
    pub const FOCUS_CHANGE: &str = "focusChange";
    pub const KEY_FOCUS_CHANGE: &str = "keyFocusChange";
    pub const MOUSE_FOCUS_CHANGE: &str = "mouseFocusChange";
}

pub mod text_event {
    pub const TEXT_INPUT: &str = "textInput";
    pub const LINK: &str = "link";
}

pub mod progress_event {
    pub const PROGRESS: &str = "progress";
    pub const SOCKET_DATA: &str = "socketData";
    pub const REDIRECT: &str = "redirect";
    pub const INIT: &str = "init";
}

pub mod io_error_event {
    pub const IO_ERROR: &str = "ioError";
    pub const SECURITY_ERROR: &str = "securityError";
    pub const STANDARD_ERROR: &str = "standardError";
}

pub mod error_event {
    pub const ERROR: &str = "error";
}

pub mod timer_event {
    pub const TIMER: &str = "timer";
    pub const TIMER_COMPLETE: &str = "timerComplete";
}

// ---------------------------------------------------------------------------
// Event
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct Event {
    pub event_type: String,
    pub bubbles: bool,
    pub cancelable: bool,
    pub target: Option<Rc<RefCell<EventDispatcher>>>,
    pub current_target: Option<Rc<RefCell<EventDispatcher>>>,
    pub event_phase: u16,
    pub default_prevented: bool,
    stop_propagation: bool,
    stop_immediate_propagation: bool,
}

impl Event {
    pub fn new(event_type: &str, bubbles: bool, cancelable: bool) -> Event {
        Event {
            event_type: event_type.to_string(),
            bubbles,
            cancelable,
            target: None,
            current_target: None,
            event_phase: 0,
            default_prevented: false,
            stop_propagation: false,
            stop_immediate_propagation: false,
        }
    }

    /// `initEvent`: reset the event to a fresh state with the
    /// given type/bubbles/cancelable.
    pub fn init_event(&mut self, event_type: &str, bubbles: bool, cancelable: bool) {
        self.event_type = event_type.to_string();
        self.bubbles = bubbles;
        self.cancelable = cancelable;
        self.target = None;
        self.current_target = None;
        self.event_phase = 0;
        self.default_prevented = false;
        self.stop_propagation = false;
        self.stop_immediate_propagation = false;
    }

    pub fn prevent_default(&mut self) {
        if self.cancelable {
            self.default_prevented = true;
        }
    }

    pub fn is_default_prevented(&self) -> bool {
        self.default_prevented
    }

    pub fn stop_propagation(&mut self) {
        self.stop_propagation = true;
    }

    pub fn stop_immediate_propagation(&mut self) {
        self.stop_propagation = true;
        self.stop_immediate_propagation = true;
    }

    pub fn is_propagation_stopped(&self) -> bool {
        self.stop_propagation
    }

    pub fn is_immediate_propagation_stopped(&self) -> bool {
        self.stop_immediate_propagation
    }

    pub fn target_name(&self) -> Option<String> {
        self.target.as_ref().map(|target| target.borrow().name.clone())
    }

    pub fn current_target_name(&self) -> Option<String> {
        self.current_target
            .as_ref()
            .map(|target| target.borrow().name.clone())
    }

    /// Clone with fresh propagation state (Flash `clone`).
    pub fn clone_event(&self) -> Event {
        Event::new(&self.event_type, self.bubbles, self.cancelable)
    }

    pub fn to_string(&self) -> String {
        format!(
            "[Event type=\"{}\" bubbles={} cancelable={} eventPhase={}]",
            self.event_type, self.bubbles, self.cancelable, self.event_phase
        )
    }
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_string())
    }
}

impl fmt::Debug for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Event")
            .field("type", &self.event_type)
            .field("bubbles", &self.bubbles)
            .field("cancelable", &self.cancelable)
            .field("target", &self.target_name())
            .field("current_target", &self.current_target_name())
            .field("event_phase", &self.event_phase)
            .field("default_prevented", &self.default_prevented)
            .finish()
    }
}

impl PartialEq for Event {
    fn eq(&self, other: &Self) -> bool {
        self.event_type == other.event_type
            && self.bubbles == other.bubbles
            && self.cancelable == other.cancelable
    }
}

// ---------------------------------------------------------------------------
// EventDispatcher
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ListenerId(u64);

#[derive(Clone)]
struct ListenerEntry {
    id: ListenerId,
    event_type: String,
    handler: Rc<dyn Fn(&mut Event)>,
    use_capture: bool,
    priority: i32,
    use_weak_reference: bool,
    registration: u64,
}

pub struct EventDispatcher {
    pub name: String,
    parent: RefCell<Option<Rc<RefCell<EventDispatcher>>>>,
    listeners: RefCell<Vec<ListenerEntry>>,
    next_id: RefCell<u64>,
    next_registration: RefCell<u64>,
}

impl EventDispatcher {
    /// Create a dispatcher handle.
    pub fn new(name: &str) -> Rc<RefCell<EventDispatcher>> {
        Rc::new(RefCell::new(EventDispatcher {
            name: name.to_string(),
            parent: RefCell::new(None),
            listeners: RefCell::new(Vec::new()),
            next_id: RefCell::new(1),
            next_registration: RefCell::new(0),
        }))
    }

    pub fn set_parent(&self, parent: Option<Rc<RefCell<EventDispatcher>>>) {
        *self.parent.borrow_mut() = parent;
    }

    pub fn parent(&self) -> Option<Rc<RefCell<EventDispatcher>>> {
        self.parent.borrow().clone()
    }

    pub fn add_event_listener(
        &self,
        event_type: &str,
        handler: Rc<dyn Fn(&mut Event)>,
        use_capture: bool,
        priority: i32,
        use_weak_reference: bool,
    ) -> ListenerId {
        let id = ListenerId(*self.next_id.borrow());
        *self.next_id.borrow_mut() += 1;
        let registration = *self.next_registration.borrow();
        *self.next_registration.borrow_mut() += 1;
        self.listeners.borrow_mut().push(ListenerEntry {
            id,
            event_type: event_type.to_string(),
            handler,
            use_capture,
            priority,
            use_weak_reference,
            registration,
        });
        id
    }

    /// Convenience: add a listener with default flags.
    pub fn on(&self, event_type: &str, handler: Rc<dyn Fn(&mut Event)>) -> ListenerId {
        self.add_event_listener(event_type, handler, false, 0, false)
    }

    /// Remove by listener identity (the `ListenerId` returned
    /// from `add_event_listener`).
    pub fn remove_event_listener_by_id(&self, id: ListenerId) -> bool {
        let mut listeners = self.listeners.borrow_mut();
        if let Some(position) = listeners.iter().position(|entry| entry.id == id) {
            listeners.remove(position);
            true
        } else {
            false
        }
    }

    /// Remove the first listener matching type/capture/priority
    /// whose handler pointer is the same allocation. (Flash
    /// removes by function reference; the CPU model keys on the
    /// `Rc` pointer.)
    pub fn remove_event_listener(
        &self,
        event_type: &str,
        handler: &Rc<dyn Fn(&mut Event)>,
        use_capture: bool,
    ) -> bool {
        let mut listeners = self.listeners.borrow_mut();
        if let Some(position) = listeners.iter().position(|entry| {
            entry.event_type == event_type
                && entry.use_capture == use_capture
                && Rc::ptr_eq(&entry.handler, handler)
        }) {
            listeners.remove(position);
            true
        } else {
            false
        }
    }

    pub fn has_event_listener(&self, event_type: &str) -> bool {
        self.listeners
            .borrow()
            .iter()
            .any(|entry| entry.event_type == event_type)
    }

    /// Whether the event would trigger on this dispatcher or
    /// any ancestor (considering capture/bubble reachability).
    pub fn will_trigger(&self, event_type: &str) -> bool {
        if self.has_event_listener(event_type) {
            return true;
        }
        // A non-bubbling event only triggers locally; the caller
        // passes the type only, so walk ancestors conservatively.
        let mut current = self.parent();
        while let Some(ancestor) = current {
            if ancestor.borrow().has_event_listener(event_type) {
                return true;
            }
            current = ancestor.borrow().parent();
        }
        false
    }

    pub fn listener_count(&self, event_type: &str) -> usize {
        self.listeners
            .borrow()
            .iter()
            .filter(|entry| entry.event_type == event_type)
            .count()
    }
}

/// Dispatch `event` on `dispatcher` (the target), walking the
/// parent chain. This is the handle-based entry point.
pub fn dispatch_on(dispatcher: &Rc<RefCell<EventDispatcher>>, event: &mut Event) -> bool {
    let mut chain: Vec<Rc<RefCell<EventDispatcher>>> = Vec::new();
    chain.push(dispatcher.clone());
    let mut current = dispatcher.borrow().parent();
    while let Some(ancestor) = current {
        chain.push(ancestor.clone());
        current = ancestor.borrow().parent();
    }
    if event.target.is_none() {
        event.target = Some(dispatcher.clone());
    }
    // Capture: root -> target's parent (all ancestors, in
    // reverse chain order, excluding the target itself).
    for node in chain.iter().rev().take(chain.len().saturating_sub(1)) {
        if event.stop_propagation {
            break;
        }
        invoke_at(node, event, EventPhase::CAPTURING_PHASE, Some(true));
    }
    if !event.stop_propagation {
        invoke_at(&chain[0], event, EventPhase::AT_TARGET, None);
    }
    if event.bubbles && !event.stop_propagation {
        for node in chain.iter().skip(1) {
            if event.stop_propagation {
                break;
            }
            invoke_at(node, event, EventPhase::BUBBLING_PHASE, Some(false));
        }
    }
    event.current_target = None;
    event.event_phase = 0;
    !(event.cancelable && event.default_prevented)
}

fn invoke_at(
    node: &Rc<RefCell<EventDispatcher>>,
    event: &mut Event,
    phase: u16,
    capture_only: Option<bool>,
) {
    let mut entries: Vec<ListenerEntry> = node
        .borrow()
        .listeners
        .borrow()
        .iter()
        .filter(|entry| {
            entry.event_type == event.event_type
                && capture_only.map_or(true, |capture| entry.use_capture == capture)
        })
        .cloned()
        .collect();
    entries.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then(a.registration.cmp(&b.registration))
    });
    for entry in entries {
        if event.stop_immediate_propagation {
            break;
        }
        event.current_target = Some(node.clone());
        event.event_phase = phase;
        (entry.handler)(event);
    }
}

// ---------------------------------------------------------------------------
// Custom event classes
// ---------------------------------------------------------------------------

#[derive(Clone, PartialEq)]
pub struct MouseEvent {
    pub base: Event,
    pub local_x: f64,
    pub local_y: f64,
    pub related_object: Option<String>,
    pub button_down: bool,
    pub delta: i32,
    pub click_count: i32,
    pub ctrl_key: bool,
    pub alt_key: bool,
    pub shift_key: bool,
}

impl MouseEvent {
    pub fn new(
        event_type: &str,
        bubbles: bool,
        cancelable: bool,
        local_x: f64,
        local_y: f64,
        related_object: Option<String>,
        button_down: bool,
        delta: i32,
        click_count: i32,
    ) -> MouseEvent {
        MouseEvent {
            base: Event::new(event_type, bubbles, cancelable),
            local_x,
            local_y,
            related_object,
            button_down,
            delta,
            click_count,
            ctrl_key: false,
            alt_key: false,
            shift_key: false,
        }
    }

    pub fn to_event(&self) -> Event {
        self.base.clone()
    }

    pub fn to_string(&self) -> String {
        format!(
            "[MouseEvent type=\"{}\" bubbles={} cancelable={} eventPhase={} localX={} localY={} relatedObject={:?} buttonDown={} delta={} clickCount={}]",
            self.base.event_type,
            self.base.bubbles,
            self.base.cancelable,
            self.base.event_phase,
            self.local_x,
            self.local_y,
            self.related_object,
            self.button_down,
            self.delta,
            self.click_count
        )
    }
}

#[derive(Clone, PartialEq)]
pub struct KeyboardEvent {
    pub base: Event,
    pub key_code: i32,
    pub char_code: i32,
    pub key_location: i32,
    pub ctrl_key: bool,
    pub alt_key: bool,
    pub shift_key: bool,
    pub meta_key: bool,
}

impl KeyboardEvent {
    pub fn new(
        event_type: &str,
        bubbles: bool,
        cancelable: bool,
        key_code: i32,
        char_code: i32,
        key_location: i32,
    ) -> KeyboardEvent {
        KeyboardEvent {
            base: Event::new(event_type, bubbles, cancelable),
            key_code,
            char_code,
            key_location,
            ctrl_key: false,
            alt_key: false,
            shift_key: false,
            meta_key: false,
        }
    }

    pub fn to_event(&self) -> Event {
        self.base.clone()
    }
}

#[derive(Clone, PartialEq)]
pub struct FocusEvent {
    pub base: Event,
    pub related_object: Option<String>,
    pub shift_key: bool,
}

impl FocusEvent {
    pub fn new(event_type: &str, bubbles: bool, cancelable: bool, related_object: Option<String>) -> FocusEvent {
        FocusEvent {
            base: Event::new(event_type, bubbles, cancelable),
            related_object,
            shift_key: false,
        }
    }

    pub fn to_event(&self) -> Event {
        self.base.clone()
    }
}

#[derive(Clone, PartialEq)]
pub struct TextEvent {
    pub base: Event,
    pub text: String,
}

impl TextEvent {
    pub fn new(event_type: &str, bubbles: bool, cancelable: bool, text: &str) -> TextEvent {
        TextEvent {
            base: Event::new(event_type, bubbles, cancelable),
            text: text.to_string(),
        }
    }

    pub fn to_event(&self) -> Event {
        self.base.clone()
    }
}

#[derive(Clone, PartialEq)]
pub struct ProgressEvent {
    pub base: Event,
    pub bytes_loaded: i32,
    pub bytes_total: i32,
}

impl ProgressEvent {
    pub fn new(event_type: &str, bubbles: bool, cancelable: bool, bytes_loaded: i32, bytes_total: i32) -> ProgressEvent {
        ProgressEvent {
            base: Event::new(event_type, bubbles, cancelable),
            bytes_loaded,
            bytes_total,
        }
    }

    pub fn to_event(&self) -> Event {
        self.base.clone()
    }

    pub fn progress_fraction(&self) -> f64 {
        if self.bytes_total > 0 {
            self.bytes_loaded as f64 / self.bytes_total as f64
        } else {
            0.0
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct IOErrorEvent {
    pub base: Event,
    pub text: String,
}

impl IOErrorEvent {
    pub fn new(event_type: &str, bubbles: bool, cancelable: bool, text: &str) -> IOErrorEvent {
        IOErrorEvent {
            base: Event::new(event_type, bubbles, cancelable),
            text: text.to_string(),
        }
    }

    pub fn to_event(&self) -> Event {
        self.base.clone()
    }
}

#[derive(Clone, PartialEq)]
pub struct ErrorEvent {
    pub base: Event,
    pub error_id: i32,
    pub error: String,
    pub level: String,
}

impl ErrorEvent {
    pub fn new(event_type: &str, bubbles: bool, cancelable: bool, error: &str) -> ErrorEvent {
        ErrorEvent {
            base: Event::new(event_type, bubbles, cancelable),
            error_id: 0,
            error: error.to_string(),
            level: "error".to_string(),
        }
    }

    pub fn to_event(&self) -> Event {
        self.base.clone()
    }
}

#[derive(Clone, PartialEq)]
pub struct TimerEvent {
    pub base: Event,
    pub count: i32,
}

impl TimerEvent {
    pub fn new(event_type: &str, bubbles: bool, cancelable: bool, count: i32) -> TimerEvent {
        TimerEvent {
            base: Event::new(event_type, bubbles, cancelable),
            count,
        }
    }

    pub fn to_event(&self) -> Event {
        self.base.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn record(log: Rc<RefCell<Vec<String>>>, label: &str) -> Rc<dyn Fn(&mut Event)> {
        let log = log.clone();
        let label = label.to_string();
        Rc::new(move |event: &mut Event| {
            log.borrow_mut().push(format!(
                "{label}@{:?} phase={} current={}",
                event.event_type,
                event.event_phase,
                event.current_target_name().unwrap_or_default()
            ));
        })
    }

    #[test]
    fn event_defaults_and_phase_constants() {
        assert_eq!(EventPhase::CAPTURING_PHASE, 1);
        assert_eq!(EventPhase::AT_TARGET, 2);
        assert_eq!(EventPhase::BUBBLING_PHASE, 3);
        let event = Event::new("click", true, true);
        assert_eq!(event.event_type, "click");
        assert!(event.bubbles && event.cancelable);
        assert_eq!(event.event_phase, 0);
        assert!(event.target.is_none());
        assert!(!event.is_default_prevented());
    }

    #[test]
    fn prevent_default_only_when_cancelable() {
        let mut event = Event::new("x", true, true);
        event.prevent_default();
        assert!(event.is_default_prevented());
        let mut event = Event::new("x", true, false);
        event.prevent_default();
        assert!(!event.is_default_prevented());
    }

    #[test]
    fn init_event_resets_state() {
        let mut event = Event::new("a", true, true);
        event.prevent_default();
        event.stop_propagation();
        event.init_event("b", false, false);
        assert_eq!(event.event_type, "b");
        assert!(!event.bubbles && !event.cancelable);
        assert!(!event.is_default_prevented());
        assert!(!event.is_propagation_stopped());
    }

    #[test]
    fn clone_and_to_string() {
        let mut event = Event::new("click", true, true);
        event.event_phase = EventPhase::AT_TARGET;
        assert_eq!(
            event.to_string(),
            "[Event type=\"click\" bubbles=true cancelable=true eventPhase=2]"
        );
        event.prevent_default();
        let cloned = event.clone_event();
        assert_eq!(cloned.event_type, "click");
        assert!(!cloned.is_default_prevented());
        assert_eq!(cloned.event_phase, 0);
        assert!(event == cloned);
    }

    #[test]
    fn capture_target_bubble_order() {
        let root = EventDispatcher::new("root");
        let middle = EventDispatcher::new("middle");
        middle.borrow().set_parent(Some(root.clone()));
        let leaf = EventDispatcher::new("leaf");
        leaf.borrow().set_parent(Some(middle.clone()));

        let log = Rc::new(RefCell::new(Vec::new()));
        root.borrow().add_event_listener("go", record(log.clone(), "root-cap"), true, 0, false);
        root.borrow().add_event_listener("go", record(log.clone(), "root-bub"), false, 0, false);
        middle.borrow().add_event_listener("go", record(log.clone(), "mid-cap"), true, 0, false);
        middle.borrow().add_event_listener("go", record(log.clone(), "mid-bub"), false, 0, false);
        leaf.borrow().add_event_listener("go", record(log.clone(), "leaf"), false, 0, false);

        let mut event = Event::new("go", true, false);
        assert!(dispatch_on(&leaf, &mut event));
        let log = log.borrow();
        assert_eq!(log.len(), 5);
        assert!(log[0].starts_with("root-cap"));
        assert!(log[1].starts_with("mid-cap"));
        assert!(log[2].starts_with("leaf"));
        assert!(log[3].starts_with("mid-bub"));
        assert!(log[4].starts_with("root-bub"));
        assert!(log[0].contains("phase=1"));
        assert!(log[2].contains("phase=2"));
        assert!(log[4].contains("phase=3"));
    }

    #[test]
    fn non_bubbling_event_skips_bubble_phase() {
        let root = EventDispatcher::new("root");
        let leaf = EventDispatcher::new("leaf");
        leaf.borrow().set_parent(Some(root.clone()));
        let log = Rc::new(RefCell::new(Vec::new()));
        root.borrow().add_event_listener("go", record(log.clone(), "root-bub"), false, 0, false);
        leaf.borrow().add_event_listener("go", record(log.clone(), "leaf"), false, 0, false);
        let mut event = Event::new("go", false, false);
        dispatch_on(&leaf, &mut event);
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn priority_and_registration_order() {
        let node = EventDispatcher::new("node");
        let log = Rc::new(RefCell::new(Vec::new()));
        node.borrow().add_event_listener("go", record(log.clone(), "low"), false, -1, false);
        node.borrow().add_event_listener("go", record(log.clone(), "high"), false, 10, false);
        node.borrow().add_event_listener("go", record(log.clone(), "mid-a"), false, 5, false);
        node.borrow().add_event_listener("go", record(log.clone(), "mid-b"), false, 5, false);
        let mut event = Event::new("go", false, false);
        dispatch_on(&node, &mut event);
        let log = log.borrow();
        assert_eq!(log.len(), 4);
        assert!(log[0].starts_with("high"));
        assert!(log[1].starts_with("mid-a"));
        assert!(log[2].starts_with("mid-b"));
        assert!(log[3].starts_with("low"));
    }

    #[test]
    fn stop_propagation_finishes_current_node() {
        let root = EventDispatcher::new("root");
        let leaf = EventDispatcher::new("leaf");
        leaf.borrow().set_parent(Some(root.clone()));
        let log = Rc::new(RefCell::new(Vec::new()));
        let log2 = log.clone();
        leaf.borrow().add_event_listener(
            "go",
            Rc::new(move |event: &mut Event| {
                log2.borrow_mut().push("first".to_string());
                event.stop_propagation();
            }),
            false,
            0,
            false,
        );
        leaf.borrow().add_event_listener("go", record(log.clone(), "second"), false, 0, false);
        root.borrow().add_event_listener("go", record(log.clone(), "root"), false, 0, false);
        let mut event = Event::new("go", true, false);
        dispatch_on(&leaf, &mut event);
        let log = log.borrow();
        assert_eq!(log.len(), 2);
        assert!(log[0] == "first");
        assert!(log[1].starts_with("second"));
    }

    #[test]
    fn stop_immediate_propagation_halts_everything() {
        let node = EventDispatcher::new("node");
        let log = Rc::new(RefCell::new(Vec::new()));
        let log2 = log.clone();
        node.borrow().add_event_listener(
            "go",
            Rc::new(move |event: &mut Event| {
                log2.borrow_mut().push("first".to_string());
                event.stop_immediate_propagation();
            }),
            false,
            0,
            false,
        );
        node.borrow().add_event_listener("go", record(log.clone(), "second"), false, 0, false);
        let mut event = Event::new("go", false, false);
        dispatch_on(&node, &mut event);
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn dispatch_returns_false_when_default_prevented() {
        let node = EventDispatcher::new("node");
        node.borrow().add_event_listener(
            "go",
            Rc::new(|event: &mut Event| event.prevent_default()),
            false,
            0,
            false,
        );
        let mut event = Event::new("go", true, true);
        assert!(!dispatch_on(&node, &mut event));
        let mut event = Event::new("go", true, false);
        assert!(dispatch_on(&node, &mut event));
    }

    #[test]
    fn remove_and_has_event_listener() {
        let node = EventDispatcher::new("node");
        let handler: Rc<dyn Fn(&mut Event)> = Rc::new(|_event: &mut Event| {});
        assert!(!node.borrow().has_event_listener("go"));
        let id = node.borrow().add_event_listener("go", handler.clone(), false, 0, false);
        assert!(node.borrow().has_event_listener("go"));
        assert!(node.borrow().remove_event_listener("go", &handler, false));
        assert!(!node.borrow().has_event_listener("go"));
        // Removal by id.
        let id2 = node.borrow().add_event_listener("go", handler.clone(), false, 0, false);
        assert!(node.borrow().remove_event_listener_by_id(id2));
        assert!(!node.borrow().remove_event_listener_by_id(id));
    }

    #[test]
    fn will_trigger_walks_ancestors() {
        let root = EventDispatcher::new("root");
        let leaf = EventDispatcher::new("leaf");
        leaf.borrow().set_parent(Some(root.clone()));
        root.borrow().add_event_listener("go", Rc::new(|_| {}), false, 0, false);
        assert!(leaf.borrow().will_trigger("go"));
        assert!(!leaf.borrow().will_trigger("nope"));
    }

    #[test]
    fn mouse_event_fields_and_defaults() {
        let event = MouseEvent::new(
            mouse_event::CLICK,
            true,
            true,
            10.0,
            20.0,
            Some("button".to_string()),
            true,
            0,
            2,
        );
        assert_eq!(event.base.event_type, mouse_event::CLICK);
        assert_eq!((event.local_x, event.local_y), (10.0, 20.0));
        assert_eq!(event.related_object, Some("button".to_string()));
        assert!(event.button_down);
        assert_eq!(event.click_count, 2);
        assert!(!event.ctrl_key);
        assert!(event.to_string().contains("localX=10"));
    }

    #[test]
    fn keyboard_event_fields() {
        let mut event = KeyboardEvent::new(keyboard_event::KEY_DOWN, true, true, 65, 97, 0);
        assert_eq!(event.key_code, 65);
        assert_eq!(event.char_code, 97);
        assert_eq!(event.key_location, 0);
        event.ctrl_key = true;
        assert!(event.ctrl_key);
        assert_eq!(event.to_event().event_type, "keyDown");
    }

    #[test]
    fn focus_text_progress_events() {
        let focus = FocusEvent::new(focus_event::FOCUS_IN, true, false, Some("field".to_string()));
        assert_eq!(focus.related_object, Some("field".to_string()));
        let text = TextEvent::new(text_event::TEXT_INPUT, true, false, "hello");
        assert_eq!(text.text, "hello");
        let progress = ProgressEvent::new(progress_event::PROGRESS, true, false, 25, 100);
        assert_eq!(progress.progress_fraction(), 0.25);
        let zero = ProgressEvent::new(progress_event::PROGRESS, true, false, 0, 0);
        assert_eq!(zero.progress_fraction(), 0.0);
    }

    #[test]
    fn error_and_timer_events() {
        let io = IOErrorEvent::new(io_error_event::IO_ERROR, true, false, "not found");
        assert_eq!(io.text, "not found");
        let error = ErrorEvent::new(error_event::ERROR, true, false, "boom");
        assert_eq!(error.error, "boom");
        assert_eq!(error.error_id, 0);
        assert_eq!(error.level, "error");
        let timer = TimerEvent::new(timer_event::TIMER, true, false, 3);
        assert_eq!(timer.count, 3);
        assert_eq!(timer.to_event().event_type, "timer");
    }

    #[test]
    fn capture_listener_at_target_fires() {
        let node = EventDispatcher::new("node");
        let log = Rc::new(RefCell::new(Vec::new()));
        node.borrow().add_event_listener("go", record(log.clone(), "cap"), true, 0, false);
        node.borrow().add_event_listener("go", record(log.clone(), "bub"), false, 0, false);
        let mut event = Event::new("go", false, false);
        dispatch_on(&node, &mut event);
        assert_eq!(log.borrow().len(), 2);
    }

    #[test]
    fn target_and_current_target_during_dispatch() {
        let root = EventDispatcher::new("root");
        let leaf = EventDispatcher::new("leaf");
        leaf.borrow().set_parent(Some(root.clone()));
        let seen = Rc::new(RefCell::new(Vec::new()));
        let seen2 = seen.clone();
        root.borrow().add_event_listener(
            "go",
            Rc::new(move |event: &mut Event| {
                seen2.borrow_mut().push((
                    event.target_name().unwrap_or_default(),
                    event.current_target_name().unwrap_or_default(),
                    event.event_phase,
                ));
            }),
            false,
            0,
            false,
        );
        let mut event = Event::new("go", true, false);
        dispatch_on(&leaf, &mut event);
        assert_eq!(
            *seen.borrow(),
            vec![("leaf".to_string(), "root".to_string(), EventPhase::BUBBLING_PHASE)]
        );
        assert!(event.current_target.is_none());
        assert_eq!(event.event_phase, 0);
        assert_eq!(event.target_name(), Some("leaf".to_string()));
    }

    #[test]
    fn weak_reference_flag_is_stored() {
        let node = EventDispatcher::new("node");
        let log = Rc::new(RefCell::new(Vec::new()));
        node.borrow().add_event_listener("go", record(log.clone(), "weak"), false, 0, true);
        assert_eq!(node.borrow().listener_count("go"), 1);
        let mut event = Event::new("go", false, false);
        dispatch_on(&node, &mut event);
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn capture_stop_propagation_blocks_target() {
        let root = EventDispatcher::new("root");
        let leaf = EventDispatcher::new("leaf");
        leaf.borrow().set_parent(Some(root.clone()));
        let log = Rc::new(RefCell::new(Vec::new()));
        let log2 = log.clone();
        root.borrow().add_event_listener(
            "go",
            Rc::new(move |event: &mut Event| {
                log2.borrow_mut().push("cap".to_string());
                event.stop_propagation();
            }),
            true,
            0,
            false,
        );
        leaf.borrow().add_event_listener("go", record(log.clone(), "leaf"), false, 0, false);
        let mut event = Event::new("go", true, false);
        dispatch_on(&leaf, &mut event);
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn bubble_stop_propagation_halts_remaining_ancestors() {
        let root = EventDispatcher::new("root");
        let middle = EventDispatcher::new("middle");
        middle.borrow().set_parent(Some(root.clone()));
        let leaf = EventDispatcher::new("leaf");
        leaf.borrow().set_parent(Some(middle.clone()));
        let log = Rc::new(RefCell::new(Vec::new()));
        let log2 = log.clone();
        middle.borrow().add_event_listener(
            "go",
            Rc::new(move |event: &mut Event| {
                log2.borrow_mut().push("mid".to_string());
                event.stop_propagation();
            }),
            false,
            0,
            false,
        );
        root.borrow().add_event_listener("go", record(log.clone(), "root"), false, 0, false);
        let mut event = Event::new("go", true, false);
        dispatch_on(&leaf, &mut event);
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn non_capture_listener_does_not_fire_in_capture_phase() {
        let root = EventDispatcher::new("root");
        let leaf = EventDispatcher::new("leaf");
        leaf.borrow().set_parent(Some(root.clone()));
        let log = Rc::new(RefCell::new(Vec::new()));
        root.borrow().add_event_listener("go", record(log.clone(), "root"), false, 0, false);
        let mut event = Event::new("go", false, false);
        dispatch_on(&leaf, &mut event);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn dispatch_with_no_listeners_returns_true() {
        let node = EventDispatcher::new("node");
        let mut event = Event::new("nothing", true, true);
        assert!(dispatch_on(&node, &mut event));
        assert_eq!(event.target_name(), Some("node".to_string()));
    }

    #[test]
    fn preset_target_is_not_overwritten() {
        let root = EventDispatcher::new("root");
        let leaf = EventDispatcher::new("leaf");
        leaf.borrow().set_parent(Some(root.clone()));
        let mut event = Event::new("go", false, false);
        event.target = Some(root.clone());
        dispatch_on(&leaf, &mut event);
        assert_eq!(event.target_name(), Some("root".to_string()));
    }

    #[test]
    fn mouse_event_to_string_and_stage_fields() {
        let mut event = MouseEvent::new(mouse_event::MOUSE_WHEEL, true, false, 1.0, 2.0, None, false, -3, 1);
        event.delta = -3;
        assert!(event.to_string().contains("delta=-3"));
        assert_eq!(event.related_object, None);
        assert!(!event.button_down);
    }

    #[test]
    fn error_event_level_and_id_mutable() {
        let mut error = ErrorEvent::new(error_event::ERROR, true, false, "bad");
        error.error_id = 3627;
        error.level = "warning".to_string();
        assert_eq!(error.error_id, 3627);
        assert_eq!(error.level, "warning");
        assert_eq!(error.to_event().event_type, "error");
    }

    #[test]
    fn progress_event_zero_total_is_safe() {
        let event = ProgressEvent::new(progress_event::PROGRESS, true, false, 10, 0);
        assert_eq!(event.progress_fraction(), 0.0);
        assert_eq!(event.bytes_loaded, 10);
    }

    #[test]
    fn parent_chain_set_and_clear() {
        let root = EventDispatcher::new("root");
        let leaf = EventDispatcher::new("leaf");
        assert!(leaf.borrow().parent().is_none());
        leaf.borrow().set_parent(Some(root.clone()));
        assert!(leaf.borrow().parent().is_some());
        leaf.borrow().set_parent(None);
        assert!(leaf.borrow().parent().is_none());
    }

    #[test]
    fn event_equality_compares_type_and_flags() {
        assert_eq!(Event::new("a", true, false), Event::new("a", true, false));
        assert_ne!(Event::new("a", true, false), Event::new("a", false, false));
        assert_ne!(Event::new("a", true, false), Event::new("b", true, false));
    }

    #[test]
    fn listener_count_filters_by_type() {
        let node = EventDispatcher::new("node");
        node.borrow().add_event_listener("a", Rc::new(|_| {}), false, 0, false);
        node.borrow().add_event_listener("a", Rc::new(|_| {}), true, 0, false);
        node.borrow().add_event_listener("b", Rc::new(|_| {}), false, 0, false);
        assert_eq!(node.borrow().listener_count("a"), 2);
        assert_eq!(node.borrow().listener_count("b"), 1);
        assert_eq!(node.borrow().listener_count("c"), 0);
    }

    #[test]
    fn on_convenience_and_constant_tables() {
        let node = EventDispatcher::new("node");
        node.borrow().on("click", Rc::new(|_| {}));
        assert!(node.borrow().has_event_listener("click"));
        assert_eq!(event::ENTER_FRAME, "enterFrame");
        assert_eq!(mouse_event::MOUSE_WHEEL, "mouseWheel");
        assert_eq!(keyboard_event::KEY_UP, "keyUp");
        assert_eq!(focus_event::FOCUS_CHANGE, "focusChange");
        assert_eq!(progress_event::SOCKET_DATA, "socketData");
        assert_eq!(timer_event::TIMER_COMPLETE, "timerComplete");
    }
}
