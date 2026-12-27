//! Clean-room, std-only model of `flash.events.EventDispatcher` and the
//! `flash.events` event hierarchy, for later AVM2 integration.
//!
//! ## Integration notes (for `src/avm2.rs`)
//! * `DispatchHub` is the host-facing hub. AVM2 native methods map to it:
//!   - `EventDispatcher.addEventListener(type, listener, useCapture,
//!     priority, useWeakReference)` -> `add_event_listener`. Duplicate
//!     (listener, capture) registrations are silently ignored at any
//!     priority; handlers run highest priority first, then in
//!     registration order within a priority.
//!   - `removeEventListener(type, listener, useCapture)` ->
//!     `remove_event_listener` (removes the matching entry from every
//!     priority bucket; the capture flag must match).
//!   - `hasEventListener(type)` -> `has_event_listener` (own list only);
//!     `willTrigger(type)` -> `will_trigger` (own list or any ancestor
//!     in the parent chain).
//!   - `dispatchEvent(event)` -> `dispatch_event`, returning
//!     `!event.is_default_prevented()` (Ruffle's AVM2 return value).
//!   - `Event` natives -> `Event::prevent_default` (only effective when
//!     cancelable), `stop_propagation`, `stop_immediate_propagation`,
//!     phase/target/currentTarget accessors.
//! * Dispatch algorithm (ported from Ruffle `avm2/events.rs`):
//!   capturing phase walks ancestors root-first with capture listeners;
//!   at-target phase runs on the target; bubbling phase walks ancestors
//!   parent-first when `bubbles` is set. `event.target`/`currentTarget`
//!   are assigned per node only when that node has handlers. Handlers
//!   are snapshotted per node when the node is reached, so removing a
//!   listener during dispatch does not affect the current node's
//!   snapshot but does affect later nodes. `stopPropagation` stops
//!   between nodes; `stopImmediatePropagation` also stops the remaining
//!   listeners of the current node. Nested `dispatchEvent` calls (including
//!   re-dispatching the same event object) are not guarded, matching
//!   Ruffle.
//! * Weak listener references: entries registered with
//!   `use_weak_reference = true` hold a `Weak` reference; dead listeners
//!   are skipped and pruned. Strong registrations keep the listener
//!   alive. (Ruffle currently ignores `useWeakReference`; this model
//!   implements it as required.)
//! * Note: Ruffle's at-target phase invokes only non-capture listeners
//!   (its `use_capture` filter is `phase == Capturing`); this model
//!   mirrors that behavior.
//! * `Event` subclasses (Mouse/Keyboard/Focus/Text/Progress/IOError/
//!   Error/Activity) carry their fields in `EventData` and implement
//!   Flash's `clone()` (full copy) and `toString()` (`formatToString`
//!   shape: `[ClassName key=value key="string" ...]`).

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::rc::{Rc, Weak};
use std::cell::RefCell;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DispatchError {
    /// Host-specific: unknown dispatcher id.
    UnknownDispatcher(u64),
    /// Host-specific: unknown listener id.
    UnknownListener(u64),
}

impl fmt::Display for DispatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DispatchError::UnknownDispatcher(id) => write!(f, "Unknown dispatcher: {id}"),
            DispatchError::UnknownListener(id) => write!(f, "Unknown listener: {id}"),
        }
    }
}

impl std::error::Error for DispatchError {}

// ---------------------------------------------------------------------------
// EventPhase / PropagationMode
// ---------------------------------------------------------------------------

/// `flash.events.EventPhase` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventPhase {
    None,
    Capturing,
    AtTarget,
    Bubbling,
}

impl EventPhase {
    pub fn as_u32(self) -> u32 {
        match self {
            EventPhase::None => 0,
            EventPhase::Capturing => 1,
            EventPhase::AtTarget => 2,
            EventPhase::Bubbling => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropagationMode {
    Allow,
    Stop,
    StopImmediate,
}

// ---------------------------------------------------------------------------
// Event subclass data
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct MouseEventData {
    pub local_x: f64,
    pub local_y: f64,
    pub stage_x: f64,
    pub stage_y: f64,
    pub related_object: Option<u64>,
    pub ctrl_key: bool,
    pub alt_key: bool,
    pub shift_key: bool,
    pub button_down: bool,
    pub delta: i32,
    pub button: i32,
}

impl Default for MouseEventData {
    fn default() -> Self {
        MouseEventData {
            local_x: 0.0,
            local_y: 0.0,
            stage_x: 0.0,
            stage_y: 0.0,
            related_object: None,
            ctrl_key: false,
            alt_key: false,
            shift_key: false,
            button_down: false,
            delta: 0,
            button: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyboardEventData {
    pub char_code: u32,
    pub key_code: u32,
    pub key_location: u32,
    pub ctrl_key: bool,
    pub alt_key: bool,
    pub shift_key: bool,
    pub key: String,
}

impl Default for KeyboardEventData {
    fn default() -> Self {
        KeyboardEventData {
            char_code: 0,
            key_code: 0,
            key_location: 0,
            ctrl_key: false,
            alt_key: false,
            shift_key: false,
            key: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FocusEventData {
    pub related_object: Option<u64>,
    pub shift_key: bool,
    pub key_code: u32,
}

impl Default for FocusEventData {
    fn default() -> Self {
        FocusEventData {
            related_object: None,
            shift_key: false,
            key_code: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextEventData {
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProgressEventData {
    pub bytes_loaded: u64,
    pub bytes_total: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IoErrorEventData {
    pub text: String,
    pub error_id: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ErrorEventData {
    pub text: String,
    pub error_id: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActivityEventData {
    pub activating: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EventData {
    Base,
    Mouse(MouseEventData),
    Keyboard(KeyboardEventData),
    Focus(FocusEventData),
    Text(TextEventData),
    Progress(ProgressEventData),
    IoError(IoErrorEventData),
    Error(ErrorEventData),
    Activity(ActivityEventData),
}

// ---------------------------------------------------------------------------
// Event
// ---------------------------------------------------------------------------

/// `flash.events.Event` (base class) with subclass data.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub event_type: String,
    pub bubbles: bool,
    pub cancelable: bool,
    /// `isDefaultPrevented()`.
    pub cancelled: bool,
    pub propagation: PropagationMode,
    pub target: Option<u64>,
    pub current_target: Option<u64>,
    pub phase: EventPhase,
    pub data: EventData,
}

impl Event {
    /// `new Event(type, bubbles, cancelable)`.
    pub fn new(event_type: &str, bubbles: bool, cancelable: bool) -> Event {
        Event {
            event_type: event_type.to_string(),
            bubbles,
            cancelable,
            cancelled: false,
            propagation: PropagationMode::Allow,
            target: None,
            current_target: None,
            phase: EventPhase::None,
            data: EventData::Base,
        }
    }

    pub fn mouse(event_type: &str, bubbles: bool, cancelable: bool, data: MouseEventData) -> Event {
        let mut event = Event::new(event_type, bubbles, cancelable);
        event.data = EventData::Mouse(data);
        event
    }

    pub fn keyboard(
        event_type: &str,
        bubbles: bool,
        cancelable: bool,
        data: KeyboardEventData,
    ) -> Event {
        let mut event = Event::new(event_type, bubbles, cancelable);
        event.data = EventData::Keyboard(data);
        event
    }

    pub fn focus(event_type: &str, bubbles: bool, cancelable: bool, data: FocusEventData) -> Event {
        let mut event = Event::new(event_type, bubbles, cancelable);
        event.data = EventData::Focus(data);
        event
    }

    pub fn text(event_type: &str, bubbles: bool, cancelable: bool, text: &str) -> Event {
        let mut event = Event::new(event_type, bubbles, cancelable);
        event.data = EventData::Text(TextEventData {
            text: text.to_string(),
        });
        event
    }

    pub fn progress(
        event_type: &str,
        bubbles: bool,
        cancelable: bool,
        bytes_loaded: u64,
        bytes_total: u64,
    ) -> Event {
        let mut event = Event::new(event_type, bubbles, cancelable);
        event.data = EventData::Progress(ProgressEventData {
            bytes_loaded,
            bytes_total,
        });
        event
    }

    pub fn io_error(event_type: &str, bubbles: bool, cancelable: bool, text: &str, error_id: u32) -> Event {
        let mut event = Event::new(event_type, bubbles, cancelable);
        event.data = EventData::IoError(IoErrorEventData {
            text: text.to_string(),
            error_id,
        });
        event
    }

    pub fn error(event_type: &str, bubbles: bool, cancelable: bool, text: &str, error_id: i32) -> Event {
        let mut event = Event::new(event_type, bubbles, cancelable);
        event.data = EventData::Error(ErrorEventData {
            text: text.to_string(),
            error_id,
        });
        event
    }

    pub fn activity(event_type: &str, bubbles: bool, cancelable: bool, activating: bool) -> Event {
        let mut event = Event::new(event_type, bubbles, cancelable);
        event.data = EventData::Activity(ActivityEventData { activating });
        event
    }

    /// `preventDefault()`: only effective when the event is cancelable.
    pub fn prevent_default(&mut self) {
        if self.cancelable {
            self.cancelled = true;
        }
    }

    pub fn is_default_prevented(&self) -> bool {
        self.cancelled
    }

    /// `stopPropagation()`: stops propagation between nodes but lets
    /// the remaining listeners of the current node run.
    pub fn stop_propagation(&mut self) {
        if self.propagation != PropagationMode::StopImmediate {
            self.propagation = PropagationMode::Stop;
        }
    }

    /// `stopImmediatePropagation()`: also stops the remaining listeners
    /// of the current node.
    pub fn stop_immediate_propagation(&mut self) {
        self.propagation = PropagationMode::StopImmediate;
    }

    pub fn is_propagation_stopped(&self) -> bool {
        self.propagation != PropagationMode::Allow
    }

    pub fn is_propagation_stopped_immediately(&self) -> bool {
        self.propagation == PropagationMode::StopImmediate
    }

    /// `clone()`: a full copy of the event (the AS3 subclass `clone()`
    /// constructors copy the documented fields; this model copies all
    /// fields).
    pub fn clone_event(&self) -> Event {
        self.clone()
    }

    // -- toString (formatToString shape) ----------------------------------------

    /// Flash `formatToString`: `[ClassName key=value key="string" ...]`.
    /// Strings are quoted; booleans/numbers/objects are bare.
    pub fn to_string(&self) -> String {
        let (class, fields): (&str, Vec<&str>) = match &self.data {
            EventData::Base => ("Event", vec!["type", "bubbles", "cancelable", "eventPhase"]),
            EventData::Mouse(_) => (
                "MouseEvent",
                vec![
                    "type", "bubbles", "cancelable", "eventPhase", "localX", "localY", "stageX",
                    "stageY", "relatedObject", "ctrlKey", "altKey", "shiftKey", "buttonDown",
                    "delta",
                ],
            ),
            EventData::Keyboard(_) => (
                "KeyboardEvent",
                vec![
                    "type", "bubbles", "cancelable", "eventPhase", "charCode", "keyCode",
                    "keyLocation", "ctrlKey", "altKey", "shiftKey",
                ],
            ),
            EventData::Focus(_) => (
                "FocusEvent",
                vec!["type", "bubbles", "cancelable", "eventPhase", "relatedObject", "shiftKey", "keyCode"],
            ),
            EventData::Text(_) => (
                "TextEvent",
                vec!["type", "bubbles", "cancelable", "eventPhase", "text"],
            ),
            EventData::Progress(_) => (
                "ProgressEvent",
                vec!["type", "bubbles", "cancelable", "eventPhase", "bytesLoaded", "bytesTotal"],
            ),
            EventData::IoError(_) => (
                "IOErrorEvent",
                vec!["type", "bubbles", "cancelable", "eventPhase", "text", "errorID"],
            ),
            EventData::Error(_) => (
                "ErrorEvent",
                vec!["type", "bubbles", "cancelable", "eventPhase", "text"],
            ),
            EventData::Activity(_) => (
                "ActivityEvent",
                vec!["type", "bubbles", "cancelable", "eventPhase", "activating"],
            ),
        };
        let mut out = format!("[{class}");
        for field in fields {
            match self.field_value(field) {
                FieldValue::Str(value) => out.push_str(&format!(" {field}=\"{value}\"")),
                FieldValue::Bare(value) => out.push_str(&format!(" {field}={value}")),
            }
        }
        out.push(']');
        out
    }

    fn field_value(&self, field: &str) -> FieldValue {
        match field {
            "type" => FieldValue::Str(self.event_type.clone()),
            "bubbles" => FieldValue::Bare(bool_str(self.bubbles)),
            "cancelable" => FieldValue::Bare(bool_str(self.cancelable)),
            "eventPhase" => FieldValue::Bare(self.phase.as_u32().to_string()),
            _ => match &self.data {
                EventData::Mouse(d) => match field {
                    "localX" => FieldValue::Bare(format_num(d.local_x)),
                    "localY" => FieldValue::Bare(format_num(d.local_y)),
                    "stageX" => FieldValue::Bare(format_num(d.stage_x)),
                    "stageY" => FieldValue::Bare(format_num(d.stage_y)),
                    "relatedObject" => FieldValue::Bare(match d.related_object {
                        Some(id) => id.to_string(),
                        None => "null".to_string(),
                    }),
                    "ctrlKey" => FieldValue::Bare(bool_str(d.ctrl_key)),
                    "altKey" => FieldValue::Bare(bool_str(d.alt_key)),
                    "shiftKey" => FieldValue::Bare(bool_str(d.shift_key)),
                    "buttonDown" => FieldValue::Bare(bool_str(d.button_down)),
                    "delta" => FieldValue::Bare(d.delta.to_string()),
                    _ => FieldValue::Bare(String::new()),
                },
                EventData::Keyboard(d) => match field {
                    "charCode" => FieldValue::Bare(d.char_code.to_string()),
                    "keyCode" => FieldValue::Bare(d.key_code.to_string()),
                    "keyLocation" => FieldValue::Bare(d.key_location.to_string()),
                    "ctrlKey" => FieldValue::Bare(bool_str(d.ctrl_key)),
                    "altKey" => FieldValue::Bare(bool_str(d.alt_key)),
                    "shiftKey" => FieldValue::Bare(bool_str(d.shift_key)),
                    _ => FieldValue::Bare(String::new()),
                },
                EventData::Focus(d) => match field {
                    "relatedObject" => FieldValue::Bare(match d.related_object {
                        Some(id) => id.to_string(),
                        None => "null".to_string(),
                    }),
                    "shiftKey" => FieldValue::Bare(bool_str(d.shift_key)),
                    "keyCode" => FieldValue::Bare(d.key_code.to_string()),
                    _ => FieldValue::Bare(String::new()),
                },
                EventData::Text(d) => match field {
                    "text" => FieldValue::Str(d.text.clone()),
                    _ => FieldValue::Bare(String::new()),
                },
                EventData::Progress(d) => match field {
                    "bytesLoaded" => FieldValue::Bare(d.bytes_loaded.to_string()),
                    "bytesTotal" => FieldValue::Bare(d.bytes_total.to_string()),
                    _ => FieldValue::Bare(String::new()),
                },
                EventData::IoError(d) => match field {
                    "text" => FieldValue::Str(d.text.clone()),
                    "errorID" => FieldValue::Bare(d.error_id.to_string()),
                    _ => FieldValue::Bare(String::new()),
                },
                EventData::Error(d) => match field {
                    "text" => FieldValue::Str(d.text.clone()),
                    _ => FieldValue::Bare(String::new()),
                },
                EventData::Activity(d) => match field {
                    "activating" => FieldValue::Bare(bool_str(d.activating)),
                    _ => FieldValue::Bare(String::new()),
                },
                EventData::Base => FieldValue::Bare(String::new()),
            },
        }
    }
}

enum FieldValue {
    Str(String),
    Bare(String),
}

fn bool_str(value: bool) -> String {
    if value { "true".to_string() } else { "false".to_string() }
}

fn format_num(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}

// ---------------------------------------------------------------------------
// Listeners
// ---------------------------------------------------------------------------

/// A listener callback. Receives a `DispatchContext` for reentrant
/// dispatcher operations plus the event being dispatched (mutable, so
/// listeners can call `preventDefault`/`stopPropagation` and
/// re-dispatch the same event object).
pub type ListenerCallback = Box<dyn FnMut(&mut DispatchContext, &mut Event)>;

/// A listener object. Listeners are shared via `Rc`; dispatchers may
/// hold strong or weak references to them.
pub struct Listener {
    pub id: u64,
    pub callback: ListenerCallback,
}

pub type ListenerRef = Rc<RefCell<Listener>>;

#[derive(Clone)]
enum ListenerHandle {
    Strong(ListenerRef),
    Weak(Weak<RefCell<Listener>>),
}

impl ListenerHandle {
    fn upgrade(&self) -> Option<ListenerRef> {
        match self {
            ListenerHandle::Strong(r) => Some(r.clone()),
            ListenerHandle::Weak(w) => w.upgrade(),
        }
    }

    fn is_weak(&self) -> bool {
        matches!(self, ListenerHandle::Weak(_))
    }
}

// ---------------------------------------------------------------------------
// Dispatch list (per dispatcher)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct ListenerEntry {
    listener_id: u64,
    handle: ListenerHandle,
    use_capture: bool,
}

/// Handlers organized by event type, priority (highest first), and
/// registration order within a priority.
#[derive(Default)]
struct DispatchList {
    map: HashMap<String, BTreeMap<i32, Vec<ListenerEntry>>>,
}

impl DispatchList {
    fn add(
        &mut self,
        event_type: &str,
        listener_id: u64,
        handle: ListenerHandle,
        use_capture: bool,
        priority: i32,
    ) {
        // Duplicates (same listener + capture flag at any priority)
        // are silently ignored.
        if let Some(priorities) = self.map.get(event_type) {
            for entries in priorities.values() {
                if entries
                    .iter()
                    .any(|e| e.listener_id == listener_id && e.use_capture == use_capture)
                {
                    return;
                }
            }
        }
        self.map
            .entry(event_type.to_string())
            .or_default()
            .entry(priority)
            .or_default()
            .push(ListenerEntry {
                listener_id,
                handle,
                use_capture,
            });
    }

    fn remove(&mut self, event_type: &str, listener_id: u64, use_capture: bool) {
        if let Some(priorities) = self.map.get_mut(event_type) {
            for entries in priorities.values_mut() {
                if let Some(pos) = entries
                    .iter()
                    .position(|e| e.listener_id == listener_id && e.use_capture == use_capture)
                {
                    entries.remove(pos);
                }
            }
        }
    }

    fn has(&self, event_type: &str) -> bool {
        self.map
            .get(event_type)
            .map(|priorities| priorities.values().any(|entries| !entries.is_empty()))
            .unwrap_or(false)
    }

    /// Handlers for an event type in execution order: highest priority
    /// first, then registration order, filtered by the capture flag.
    fn snapshot(&self, event_type: &str, use_capture: bool) -> Vec<ListenerEntry> {
        let mut out = Vec::new();
        if let Some(priorities) = self.map.get(event_type) {
            for entries in priorities.values().rev() {
                for entry in entries {
                    if entry.use_capture == use_capture {
                        out.push(entry.clone());
                    }
                }
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// EventDispatcher and hub
// ---------------------------------------------------------------------------

/// An `flash.events.EventDispatcher` node. `parent` links form the
/// hierarchy used for the capturing/bubbling phases and `willTrigger`.
pub struct EventDispatcher {
    pub id: u64,
    pub parent: Option<u64>,
    listeners: DispatchList,
}

/// Host-facing hub owning all dispatchers and listener objects.
pub struct DispatchHub {
    next_id: u64,
    dispatchers: HashMap<u64, EventDispatcher>,
}

impl Default for DispatchHub {
    fn default() -> Self {
        DispatchHub::new()
    }
}

impl DispatchHub {
    pub fn new() -> DispatchHub {
        DispatchHub {
            next_id: 0,
            dispatchers: HashMap::new(),
        }
    }

    fn alloc_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Create a new dispatcher node.
    pub fn create_dispatcher(&mut self) -> u64 {
        let id = self.alloc_id();
        self.dispatchers.insert(
            id,
            EventDispatcher {
                id,
                parent: None,
                listeners: DispatchList::default(),
            },
        );
        id
    }

    /// Set the parent link used for event flow and `willTrigger`.
    pub fn set_parent(&mut self, child: u64, parent: Option<u64>) -> Result<(), DispatchError> {
        let dispatcher = self
            .dispatchers
            .get_mut(&child)
            .ok_or(DispatchError::UnknownDispatcher(child))?;
        dispatcher.parent = parent;
        Ok(())
    }

    pub fn dispatcher(&self, id: u64) -> Option<&EventDispatcher> {
        self.dispatchers.get(&id)
    }

    pub fn parent_of(&self, id: u64) -> Option<u64> {
        self.dispatchers.get(&id).and_then(|d| d.parent)
    }

    /// Create a listener object. The returned `ListenerRef` is the
    /// caller's strong reference; dispatchers registered with
    /// `use_weak_reference` hold only a weak reference to it.
    pub fn create_listener(&mut self, callback: ListenerCallback) -> ListenerRef {
        let id = self.alloc_id();
        Rc::new(RefCell::new(Listener { id, callback }))
    }

    pub fn listener_id(listener: &ListenerRef) -> u64 {
        listener.borrow().id
    }

    /// `addEventListener`. Duplicate (listener, capture) registrations
    /// are silently ignored at any priority.
    pub fn add_event_listener(
        &mut self,
        dispatcher: u64,
        event_type: &str,
        listener: &ListenerRef,
        use_capture: bool,
        priority: i32,
        use_weak_reference: bool,
    ) -> Result<(), DispatchError> {
        let listener_id = Self::listener_id(listener);
        let handle = if use_weak_reference {
            ListenerHandle::Weak(Rc::downgrade(listener))
        } else {
            ListenerHandle::Strong(listener.clone())
        };
        let node = self
            .dispatchers
            .get_mut(&dispatcher)
            .ok_or(DispatchError::UnknownDispatcher(dispatcher))?;
        node.listeners
            .add(event_type, listener_id, handle, use_capture, priority);
        Ok(())
    }

    /// `removeEventListener`. The capture flag must match; removal
    /// applies at every priority bucket.
    pub fn remove_event_listener(
        &mut self,
        dispatcher: u64,
        event_type: &str,
        listener_id: u64,
        use_capture: bool,
    ) -> Result<(), DispatchError> {
        let node = self
            .dispatchers
            .get_mut(&dispatcher)
            .ok_or(DispatchError::UnknownDispatcher(dispatcher))?;
        node.listeners.remove(event_type, listener_id, use_capture);
        Ok(())
    }

    /// `hasEventListener`: own dispatch list only. Dead weak
    /// listeners are pruned.
    pub fn has_event_listener(&mut self, dispatcher: u64, event_type: &str) -> Result<bool, DispatchError> {
        let node = self
            .dispatchers
            .get_mut(&dispatcher)
            .ok_or(DispatchError::UnknownDispatcher(dispatcher))?;
        node.listeners.prune_dead();
        Ok(node.listeners.has(event_type))
    }

    /// `willTrigger`: own list or any ancestor in the parent chain.
    pub fn will_trigger(&mut self, dispatcher: u64, event_type: &str) -> Result<bool, DispatchError> {
        if self.has_event_listener(dispatcher, event_type)? {
            return Ok(true);
        }
        let mut current = self.parent_of(dispatcher);
        while let Some(parent) = current {
            if self.has_event_listener(parent, event_type)? {
                return Ok(true);
            }
            current = self.parent_of(parent);
        }
        Ok(false)
    }

    // -- dispatch ----------------------------------------------------------------

    /// `dispatchEvent(event)`. Returns `!event.is_default_prevented()`
    /// (the AVM2 native return value). The event's phase, target and
    /// currentTarget are mutated during dispatch; nested dispatches
    /// (including re-dispatching the same event object) are not
    /// guarded, matching Ruffle.
    pub fn dispatch_event(&mut self, dispatcher: u64, event: &mut Event) -> Result<bool, DispatchError> {
        if !self.dispatchers.contains_key(&dispatcher) {
            return Err(DispatchError::UnknownDispatcher(dispatcher));
        }
        let target = dispatcher;
        // Ancestor chain (target's parents, nearest first).
        let mut ancestors = Vec::new();
        let mut current = self.parent_of(target);
        while let Some(parent) = current {
            ancestors.push(parent);
            current = self.parent_of(parent);
        }
        // Capturing phase: root first, down to the target's parent.
        event.phase = EventPhase::Capturing;
        for ancestor in ancestors.iter().rev() {
            if event.is_propagation_stopped() {
                break;
            }
            self.dispatch_to_node(*ancestor, target, event)?;
        }
        // At-target phase.
        event.phase = EventPhase::AtTarget;
        if !event.is_propagation_stopped() {
            self.dispatch_to_node(dispatcher, target, event)?;
        }
        // Bubbling phase: parent first, up to the root.
        event.phase = EventPhase::Bubbling;
        if event.bubbles {
            for ancestor in &ancestors {
                if event.is_propagation_stopped() {
                    break;
                }
                self.dispatch_to_node(*ancestor, target, event)?;
            }
        }
        Ok(!event.is_default_prevented())
    }

    /// Call all handlers of one node for the event's current phase.
    /// `event.target`/`currentTarget` are assigned only when the node
    /// has handlers (Ruffle behavior).
    fn dispatch_to_node(&mut self, node: u64, real_target: u64, event: &mut Event) -> Result<(), DispatchError> {
        if !self.dispatchers.contains_key(&node) {
            return Err(DispatchError::UnknownDispatcher(node));
        }
        let use_capture = event.phase == EventPhase::Capturing;
        // Snapshot handlers for this node when it is reached; removals
        // during this node's dispatch do not affect the snapshot.
        let entries = {
            let dispatcher = self.dispatchers.get_mut(&node).expect("checked above");
            dispatcher.listeners.snapshot_pruned(&event.event_type, use_capture)
        };
        if !entries.is_empty() {
            event.target = Some(real_target);
            event.current_target = Some(node);
        }
        for entry in entries {
            if event.is_propagation_stopped_immediately() {
                break;
            }
            let Some(listener) = entry.handle.upgrade() else {
                // Dead weak listener: skip.
                continue;
            };
            // Take the callback out so reentrant dispatch (including
            // re-entering the same listener) cannot double-borrow it;
            // a re-entrant call into the same listener is a no-op.
            let mut callback = {
                let mut borrowed = listener.borrow_mut();
                std::mem::replace(&mut borrowed.callback, Box::new(|_, _| {}))
            };
            let mut context = DispatchContext { hub: self };
            callback(&mut context, event);
            listener.borrow_mut().callback = callback;
        }
        Ok(())
    }
}

impl DispatchList {
    /// Snapshot handlers in execution order, pruning dead weak
    /// listeners.
    fn snapshot_pruned(&mut self, event_type: &str, use_capture: bool) -> Vec<ListenerEntry> {
        self.prune_dead();
        self.snapshot(event_type, use_capture)
    }

    fn prune_dead(&mut self) {
        for priorities in self.map.values_mut() {
            for entries in priorities.values_mut() {
                entries.retain(|entry| !entry.handle.is_weak() || entry.handle.upgrade().is_some());
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Reentrant dispatch context (passed to listeners)
// ---------------------------------------------------------------------------

/// Handle passed to listener callbacks for reentrant dispatcher
/// operations (`addEventListener`/`removeEventListener`/`dispatchEvent`/
/// `hasEventListener`/`willTrigger`).
pub struct DispatchContext<'a> {
    hub: &'a mut DispatchHub,
}

impl<'a> DispatchContext<'a> {
    pub fn add_event_listener(
        &mut self,
        dispatcher: u64,
        event_type: &str,
        listener: &ListenerRef,
        use_capture: bool,
        priority: i32,
        use_weak_reference: bool,
    ) -> Result<(), DispatchError> {
        self.hub.add_event_listener(
            dispatcher,
            event_type,
            listener,
            use_capture,
            priority,
            use_weak_reference,
        )
    }

    pub fn remove_event_listener(
        &mut self,
        dispatcher: u64,
        event_type: &str,
        listener_id: u64,
        use_capture: bool,
    ) -> Result<(), DispatchError> {
        self.hub
            .remove_event_listener(dispatcher, event_type, listener_id, use_capture)
    }

    pub fn dispatch_event(&mut self, dispatcher: u64, event: &mut Event) -> Result<bool, DispatchError> {
        self.hub.dispatch_event(dispatcher, event)
    }

    pub fn has_event_listener(&mut self, dispatcher: u64, event_type: &str) -> Result<bool, DispatchError> {
        self.hub.has_event_listener(dispatcher, event_type)
    }

    pub fn will_trigger(&mut self, dispatcher: u64, event_type: &str) -> Result<bool, DispatchError> {
        self.hub.will_trigger(dispatcher, event_type)
    }

    pub fn parent_of(&self, dispatcher: u64) -> Option<u64> {
        self.hub.parent_of(dispatcher)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn recording_listener(
        hub: &mut DispatchHub,
        label: &'static str,
        log: Rc<RefCell<Vec<String>>>,
    ) -> ListenerRef {
        hub.create_listener(Box::new(move |_context, event| {
            log.borrow_mut()
                .push(format!("{}:phase{}", label, event.phase.as_u32()));
        }))
    }

    fn chain(hub: &mut DispatchHub) -> (u64, u64, u64) {
        let grandparent = hub.create_dispatcher();
        let parent = hub.create_dispatcher();
        let child = hub.create_dispatcher();
        hub.set_parent(parent, Some(grandparent)).unwrap();
        hub.set_parent(child, Some(parent)).unwrap();
        (grandparent, parent, child)
    }

    // -- Event data model -----------------------------------------------------------

    #[test]
    fn event_defaults() {
        let event = Event::new("click", false, false);
        assert_eq!(event.event_type, "click");
        assert!(!event.bubbles);
        assert!(!event.cancelable);
        assert!(!event.is_default_prevented());
        assert_eq!(event.phase, EventPhase::None);
        assert_eq!(event.phase.as_u32(), 0);
        assert!(event.target.is_none());
        assert!(event.current_target.is_none());
        assert!(!event.is_propagation_stopped());
    }

    #[test]
    fn event_phase_values() {
        assert_eq!(EventPhase::None.as_u32(), 0);
        assert_eq!(EventPhase::Capturing.as_u32(), 1);
        assert_eq!(EventPhase::AtTarget.as_u32(), 2);
        assert_eq!(EventPhase::Bubbling.as_u32(), 3);
    }

    #[test]
    fn prevent_default_requires_cancelable() {
        let mut event = Event::new("click", false, false);
        event.prevent_default();
        assert!(!event.is_default_prevented());
        let mut event = Event::new("click", false, true);
        event.prevent_default();
        assert!(event.is_default_prevented());
    }

    #[test]
    fn propagation_modes() {
        let mut event = Event::new("click", false, false);
        event.stop_propagation();
        assert!(event.is_propagation_stopped());
        assert!(!event.is_propagation_stopped_immediately());
        event.stop_immediate_propagation();
        assert!(event.is_propagation_stopped_immediately());
        // stopPropagation does not downgrade StopImmediate.
        event.stop_propagation();
        assert!(event.is_propagation_stopped_immediately());
    }

    #[test]
    fn event_clone_is_independent() {
        let event = Event::text("textInput", true, false, "hello");
        let clone = event.clone_event();
        assert_eq!(clone, event);
        let mut clone = clone;
        clone.prevent_default();
        clone.event_type = "changed".to_string();
        assert_ne!(clone, event);
        assert_eq!(event.event_type, "textInput");
    }

    // -- toString ---------------------------------------------------------------------

    #[test]
    fn to_string_base_event() {
        let event = Event::new("click", false, true);
        assert_eq!(
            event.to_string(),
            "[Event type=\"click\" bubbles=false cancelable=true eventPhase=0]"
        );
    }

    #[test]
    fn to_string_mouse_event() {
        let data = MouseEventData {
            local_x: 1.5,
            local_y: 2.0,
            stage_x: 10.0,
            stage_y: 20.0,
            related_object: None,
            ctrl_key: true,
            alt_key: false,
            shift_key: true,
            button_down: false,
            delta: -1,
            button: 0,
        };
        let event = Event::mouse("mouseMove", true, true, data);
        assert_eq!(
            event.to_string(),
            "[MouseEvent type=\"mouseMove\" bubbles=true cancelable=true eventPhase=0 localX=1.5 localY=2 stageX=10 stageY=20 relatedObject=null ctrlKey=true altKey=false shiftKey=true buttonDown=false delta=-1]"
        );
    }

    #[test]
    fn to_string_keyboard_event() {
        let data = KeyboardEventData {
            char_code: 65,
            key_code: 65,
            key_location: 0,
            ctrl_key: false,
            alt_key: false,
            shift_key: false,
            key: "a".to_string(),
        };
        let event = Event::keyboard("keyDown", true, false, data);
        assert_eq!(
            event.to_string(),
            "[KeyboardEvent type=\"keyDown\" bubbles=true cancelable=false eventPhase=0 charCode=65 keyCode=65 keyLocation=0 ctrlKey=false altKey=false shiftKey=false]"
        );
    }

    #[test]
    fn to_string_text_and_progress_events() {
        let event = Event::text("textInput", true, false, "hello");
        assert_eq!(
            event.to_string(),
            "[TextEvent type=\"textInput\" bubbles=true cancelable=false eventPhase=0 text=\"hello\"]"
        );
        let event = Event::progress("progress", false, false, 512, 1024);
        assert_eq!(
            event.to_string(),
            "[ProgressEvent type=\"progress\" bubbles=false cancelable=false eventPhase=0 bytesLoaded=512 bytesTotal=1024]"
        );
    }

    #[test]
    fn to_string_ioerror_error_activity_focus_events() {
        let event = Event::io_error("ioError", false, false, "fail", 2032);
        assert_eq!(
            event.to_string(),
            "[IOErrorEvent type=\"ioError\" bubbles=false cancelable=false eventPhase=0 text=\"fail\" errorID=2032]"
        );
        let event = Event::error("error", false, false, "oops", -1);
        assert_eq!(
            event.to_string(),
            "[ErrorEvent type=\"error\" bubbles=false cancelable=false eventPhase=0 text=\"oops\"]"
        );
        let event = Event::activity("activity", false, false, true);
        assert_eq!(
            event.to_string(),
            "[ActivityEvent type=\"activity\" bubbles=false cancelable=false eventPhase=0 activating=true]"
        );
        let event = Event::focus(
            "focusIn",
            false,
            false,
            FocusEventData {
                related_object: None,
                shift_key: false,
                key_code: 9,
            },
        );
        assert_eq!(
            event.to_string(),
            "[FocusEvent type=\"focusIn\" bubbles=false cancelable=false eventPhase=0 relatedObject=null shiftKey=false keyCode=9]"
        );
    }

    #[test]
    fn to_string_reflects_dispatch_phase() {
        let mut hub = DispatchHub::new();
        let dispatcher = hub.create_dispatcher();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let seen_clone = seen.clone();
        let listener = hub.create_listener(Box::new(move |_context, event| {
            seen_clone.borrow_mut().push(event.to_string());
        }));
        hub.add_event_listener(dispatcher, "click", &listener, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", false, false);
        hub.dispatch_event(dispatcher, &mut event).unwrap();
        let seen = seen.borrow();
        assert_eq!(seen.len(), 1);
        assert!(seen[0].contains("eventPhase=2"), "string: {}", seen[0]);
    }

    // -- listener registration -----------------------------------------------------------

    #[test]
    fn add_remove_and_has_event_listener() {
        let mut hub = DispatchHub::new();
        let dispatcher = hub.create_dispatcher();
        let listener = hub.create_listener(Box::new(|_, _| {}));
        let listener_id = DispatchHub::listener_id(&listener);
        assert!(!hub.has_event_listener(dispatcher, "click").unwrap());
        hub.add_event_listener(dispatcher, "click", &listener, false, 0, false)
            .unwrap();
        assert!(hub.has_event_listener(dispatcher, "click").unwrap());
        // Wrong capture flag does not remove.
        hub.remove_event_listener(dispatcher, "click", listener_id, true)
            .unwrap();
        assert!(hub.has_event_listener(dispatcher, "click").unwrap());
        hub.remove_event_listener(dispatcher, "click", listener_id, false)
            .unwrap();
        assert!(!hub.has_event_listener(dispatcher, "click").unwrap());
    }

    #[test]
    fn duplicate_registration_ignored() {
        let mut hub = DispatchHub::new();
        let dispatcher = hub.create_dispatcher();
        let calls = Rc::new(RefCell::new(0));
        let calls_clone = calls.clone();
        let listener = hub.create_listener(Box::new(move |_, _| {
            *calls_clone.borrow_mut() += 1;
        }));
        hub.add_event_listener(dispatcher, "click", &listener, false, 0, false)
            .unwrap();
        hub.add_event_listener(dispatcher, "click", &listener, false, 5, false)
            .unwrap();
        let mut event = Event::new("click", false, false);
        hub.dispatch_event(dispatcher, &mut event).unwrap();
        assert_eq!(*calls.borrow(), 1);
    }

    #[test]
    fn same_listener_capture_and_bubble_both_registered() {
        let mut hub = DispatchHub::new();
        let (_grandparent, parent, child) = chain(&mut hub);
        let log = Rc::new(RefCell::new(Vec::new()));
        let listener = recording_listener(&mut hub, "parent", log.clone());
        hub.add_event_listener(parent, "click", &listener, true, 0, false)
            .unwrap();
        hub.add_event_listener(parent, "click", &listener, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", true, false);
        hub.dispatch_event(child, &mut event).unwrap();
        let log = log.borrow();
        assert!(log.contains(&"parent:phase1".to_string()));
        assert!(log.contains(&"parent:phase3".to_string()));
    }

    #[test]
    fn capture_listener_on_target_does_not_fire_at_target() {
        let mut hub = DispatchHub::new();
        let (_grandparent, _parent, child) = chain(&mut hub);
        let log = Rc::new(RefCell::new(Vec::new()));
        let listener = recording_listener(&mut hub, "child-capture", log.clone());
        hub.add_event_listener(child, "click", &listener, true, 0, false)
            .unwrap();
        let mut event = Event::new("click", true, false);
        hub.dispatch_event(child, &mut event).unwrap();
        // Ruffle's at-target phase invokes only non-capture listeners.
        assert!(log.borrow().is_empty());
        // ... but it fires when the node is an ancestor of another target.
        let grandchild = hub.create_dispatcher();
        hub.set_parent(grandchild, Some(child)).unwrap();
        let mut event = Event::new("click", true, false);
        hub.dispatch_event(grandchild, &mut event).unwrap();
        assert!(log.borrow().contains(&"child-capture:phase1".to_string()));
    }

    #[test]
    fn priority_order_and_registration_order() {
        let mut hub = DispatchHub::new();
        let dispatcher = hub.create_dispatcher();
        let log = Rc::new(RefCell::new(Vec::new()));
        let low = recording_listener(&mut hub, "low", log.clone());
        let high = recording_listener(&mut hub, "high", log.clone());
        let mid1 = recording_listener(&mut hub, "mid1", log.clone());
        let mid2 = recording_listener(&mut hub, "mid2", log.clone());
        hub.add_event_listener(dispatcher, "click", &low, false, -5, false)
            .unwrap();
        hub.add_event_listener(dispatcher, "click", &mid1, false, 0, false)
            .unwrap();
        hub.add_event_listener(dispatcher, "click", &high, false, 10, false)
            .unwrap();
        hub.add_event_listener(dispatcher, "click", &mid2, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", false, false);
        hub.dispatch_event(dispatcher, &mut event).unwrap();
        let labels: Vec<String> = log
            .borrow()
            .iter()
            .map(|entry| entry.split(':').next().unwrap().to_string())
            .collect();
        assert_eq!(labels, vec!["high", "mid1", "mid2", "low"]);
    }

    // -- dispatch phases and event flow -----------------------------------------------------

    #[test]
    fn dispatch_phases_targets_and_order() {
        let mut hub = DispatchHub::new();
        let (grandparent, parent, child) = chain(&mut hub);
        let log = Rc::new(RefCell::new(Vec::new()));
        let gp_capture = recording_listener(&mut hub, "gp-capture", log.clone());
        let gp_bubble = recording_listener(&mut hub, "gp-bubble", log.clone());
        let p_capture = recording_listener(&mut hub, "p-capture", log.clone());
        let p_bubble = recording_listener(&mut hub, "p-bubble", log.clone());
        let c_bubble = recording_listener(&mut hub, "c-bubble", log.clone());
        hub.add_event_listener(grandparent, "click", &gp_capture, true, 0, false)
            .unwrap();
        hub.add_event_listener(grandparent, "click", &gp_bubble, false, 0, false)
            .unwrap();
        hub.add_event_listener(parent, "click", &p_capture, true, 0, false)
            .unwrap();
        hub.add_event_listener(parent, "click", &p_bubble, false, 0, false)
            .unwrap();
        hub.add_event_listener(child, "click", &c_bubble, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", true, false);
        hub.dispatch_event(child, &mut event).unwrap();
        assert_eq!(
            log.borrow().as_slice(),
            &[
                "gp-capture:phase1",
                "p-capture:phase1",
                "c-bubble:phase2",
                "p-bubble:phase3",
                "gp-bubble:phase3",
            ]
        );
        // After a bubbling dispatch the phase remains Bubbling (Ruffle
        // does not reset it).
        assert_eq!(event.phase, EventPhase::Bubbling);
        assert_eq!(event.target, Some(child));
        assert_eq!(event.current_target, Some(grandparent));
    }

    #[test]
    fn non_bubbling_skips_bubble_phase() {
        let mut hub = DispatchHub::new();
        let (_grandparent, parent, child) = chain(&mut hub);
        let log = Rc::new(RefCell::new(Vec::new()));
        let p_capture = recording_listener(&mut hub, "p-capture", log.clone());
        let p_bubble = recording_listener(&mut hub, "p-bubble", log.clone());
        let c_bubble = recording_listener(&mut hub, "c-bubble", log.clone());
        hub.add_event_listener(parent, "click", &p_capture, true, 0, false)
            .unwrap();
        hub.add_event_listener(parent, "click", &p_bubble, false, 0, false)
            .unwrap();
        hub.add_event_listener(child, "click", &c_bubble, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", false, false);
        hub.dispatch_event(child, &mut event).unwrap();
        assert_eq!(
            log.borrow().as_slice(),
            &["p-capture:phase1", "c-bubble:phase2"]
        );
        // Ruffle sets the phase to Bubbling even when the event does
        // not bubble (the phase assignment precedes the bubbles check).
        assert_eq!(event.phase, EventPhase::Bubbling);
    }

    #[test]
    fn dispatch_no_listeners_leaves_target_unset() {
        let mut hub = DispatchHub::new();
        let dispatcher = hub.create_dispatcher();
        let mut event = Event::new("click", true, false);
        let result = hub.dispatch_event(dispatcher, &mut event).unwrap();
        assert!(result);
        assert!(event.target.is_none());
        assert!(event.current_target.is_none());
    }

    #[test]
    fn target_set_only_at_nodes_with_handlers() {
        let mut hub = DispatchHub::new();
        let (_grandparent, parent, child) = chain(&mut hub);
        let log = Rc::new(RefCell::new(Vec::new()));
        let p_bubble = recording_listener(&mut hub, "p-bubble", log);
        hub.add_event_listener(parent, "click", &p_bubble, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", true, false);
        hub.dispatch_event(child, &mut event).unwrap();
        assert_eq!(event.target, Some(child));
        assert_eq!(event.current_target, Some(parent));
    }

    #[test]
    fn dispatch_unknown_dispatcher_errors() {
        let mut hub = DispatchHub::new();
        let mut event = Event::new("click", false, false);
        let err = hub.dispatch_event(999, &mut event).unwrap_err();
        assert_eq!(err, DispatchError::UnknownDispatcher(999));
        assert!(hub.will_trigger(999, "click").is_err());
    }

    // -- propagation control ------------------------------------------------------------------

    #[test]
    fn stop_propagation_between_nodes() {
        let mut hub = DispatchHub::new();
        let (grandparent, parent, child) = chain(&mut hub);
        let log = Rc::new(RefCell::new(Vec::new()));
        let gp_capture = recording_listener(&mut hub, "gp-capture", log.clone());
        hub.add_event_listener(grandparent, "click", &gp_capture, true, 0, false)
            .unwrap();
        let stopper = hub.create_listener(Box::new(|_context, event| {
            event.stop_propagation();
        }));
        hub.add_event_listener(parent, "click", &stopper, true, 0, false)
            .unwrap();
        let c_bubble = recording_listener(&mut hub, "c-bubble", log.clone());
        hub.add_event_listener(child, "click", &c_bubble, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", true, false);
        hub.dispatch_event(child, &mut event).unwrap();
        let log = log.borrow();
        assert!(log.contains(&"gp-capture:phase1".to_string()));
        // At-target and bubbling phases were skipped.
        assert!(!log.contains(&"c-bubble:phase2".to_string()));
    }

    #[test]
    fn stop_immediate_within_node_skips_siblings() {
        let mut hub = DispatchHub::new();
        let dispatcher = hub.create_dispatcher();
        let log = Rc::new(RefCell::new(Vec::new()));
        let first = hub.create_listener(Box::new(|_context, event| {
            event.stop_immediate_propagation();
        }));
        let second = recording_listener(&mut hub, "second", log.clone());
        hub.add_event_listener(dispatcher, "click", &first, false, 10, false)
            .unwrap();
        hub.add_event_listener(dispatcher, "click", &second, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", false, false);
        hub.dispatch_event(dispatcher, &mut event).unwrap();
        assert!(log.borrow().is_empty());
        assert!(event.is_propagation_stopped_immediately());
    }

    #[test]
    fn stop_propagation_within_node_allows_siblings() {
        let mut hub = DispatchHub::new();
        let (grandparent, _parent, child) = chain(&mut hub);
        let log = Rc::new(RefCell::new(Vec::new()));
        let first = hub.create_listener(Box::new(|_context, event| {
            event.stop_propagation();
        }));
        let second = recording_listener(&mut hub, "second", log.clone());
        let gp_bubble = recording_listener(&mut hub, "gp-bubble", log.clone());
        hub.add_event_listener(child, "click", &first, false, 10, false)
            .unwrap();
        hub.add_event_listener(child, "click", &second, false, 0, false)
            .unwrap();
        hub.add_event_listener(grandparent, "click", &gp_bubble, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", true, false);
        hub.dispatch_event(child, &mut event).unwrap();
        let log = log.borrow();
        // The sibling listener on the same node still runs.
        assert!(log.contains(&"second:phase2".to_string()));
        // Propagation to other nodes is stopped.
        assert!(!log.contains(&"gp-bubble:phase3".to_string()));
    }

    // -- dispatch return value and cancellation -------------------------------------------------

    #[test]
    fn dispatch_returns_not_cancelled() {
        let mut hub = DispatchHub::new();
        let dispatcher = hub.create_dispatcher();
        let preventer = hub.create_listener(Box::new(|_context, event| {
            event.prevent_default();
        }));
        hub.add_event_listener(dispatcher, "click", &preventer, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", false, true);
        let result = hub.dispatch_event(dispatcher, &mut event).unwrap();
        assert!(!result);
        assert!(event.is_default_prevented());
        // Non-cancelable events cannot be prevented.
        let mut event = Event::new("click", false, false);
        let result = hub.dispatch_event(dispatcher, &mut event).unwrap();
        assert!(result);
        assert!(!event.is_default_prevented());
    }

    // -- willTrigger -----------------------------------------------------------------------------

    #[test]
    fn will_trigger_checks_ancestors() {
        let mut hub = DispatchHub::new();
        let (grandparent, parent, child) = chain(&mut hub);
        let listener = hub.create_listener(Box::new(|_, _| {}));
        hub.add_event_listener(grandparent, "click", &listener, false, 0, false)
            .unwrap();
        assert!(!hub.has_event_listener(child, "click").unwrap());
        assert!(hub.will_trigger(child, "click").unwrap());
        assert!(hub.will_trigger(parent, "click").unwrap());
        assert!(hub.will_trigger(grandparent, "click").unwrap());
        assert!(!hub.will_trigger(child, "other").unwrap());
        // Own listener makes willTrigger true directly.
        hub.add_event_listener(child, "other", &listener, false, 0, false)
            .unwrap();
        assert!(hub.will_trigger(child, "other").unwrap());
    }

    // -- removal and addition during dispatch ---------------------------------------------------------

    #[test]
    fn removal_during_dispatch_same_node_uses_snapshot() {
        let mut hub = DispatchHub::new();
        let dispatcher = hub.create_dispatcher();
        let log = Rc::new(RefCell::new(Vec::new()));
        let second = recording_listener(&mut hub, "second", log.clone());
        let second_id = DispatchHub::listener_id(&second);
        let remover = hub.create_listener(Box::new(move |context, _event| {
            context
                .remove_event_listener(dispatcher, "click", second_id, false)
                .unwrap();
        }));
        hub.add_event_listener(dispatcher, "click", &remover, false, 10, false)
            .unwrap();
        hub.add_event_listener(dispatcher, "click", &second, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", false, false);
        hub.dispatch_event(dispatcher, &mut event).unwrap();
        // The snapshot was taken before the removal, so the second
        // listener still runs during this dispatch.
        assert!(log.borrow().contains(&"second:phase2".to_string()));
        // ... but it is gone for the next dispatch.
        let mut event = Event::new("click", false, false);
        hub.dispatch_event(dispatcher, &mut event).unwrap();
        assert_eq!(
            log.borrow()
                .iter()
                .filter(|entry| entry.starts_with("second"))
                .count(),
            1
        );
    }

    #[test]
    fn removal_during_dispatch_affects_later_nodes() {
        let mut hub = DispatchHub::new();
        let (_grandparent, parent, child) = chain(&mut hub);
        let log = Rc::new(RefCell::new(Vec::new()));
        let p_bubble = recording_listener(&mut hub, "p-bubble", log.clone());
        let p_bubble_id = DispatchHub::listener_id(&p_bubble);
        let child_remover = hub.create_listener(Box::new(move |context, _event| {
            context
                .remove_event_listener(parent, "click", p_bubble_id, false)
                .unwrap();
        }));
        hub.add_event_listener(child, "click", &child_remover, false, 0, false)
            .unwrap();
        hub.add_event_listener(parent, "click", &p_bubble, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", true, false);
        hub.dispatch_event(child, &mut event).unwrap();
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn add_during_dispatch_waits_for_next_dispatch() {
        let mut hub = DispatchHub::new();
        let dispatcher = hub.create_dispatcher();
        let log = Rc::new(RefCell::new(Vec::new()));
        let added_log = log.clone();
        let added = hub.create_listener(Box::new(move |_context, _event| {
            added_log.borrow_mut().push("added".to_string());
        }));
        let adder_log = log.clone();
        let adder = hub.create_listener(Box::new(move |context, _event| {
            adder_log.borrow_mut().push("adder".to_string());
            context
                .add_event_listener(dispatcher, "click", &added, false, 0, false)
                .unwrap();
        }));
        hub.add_event_listener(dispatcher, "click", &adder, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", false, false);
        hub.dispatch_event(dispatcher, &mut event).unwrap();
        assert!(!log.borrow().contains(&"added".to_string()));
        let mut event = Event::new("click", false, false);
        hub.dispatch_event(dispatcher, &mut event).unwrap();
        assert!(log.borrow().contains(&"added".to_string()));
    }

    // -- weak listener references ---------------------------------------------------------------------

    #[test]
    fn weak_listener_dies_when_dropped() {
        let mut hub = DispatchHub::new();
        let dispatcher = hub.create_dispatcher();
        let calls = Rc::new(RefCell::new(0));
        let calls_clone = calls.clone();
        let listener = hub.create_listener(Box::new(move |_, _| {
            *calls_clone.borrow_mut() += 1;
        }));
        hub.add_event_listener(dispatcher, "click", &listener, false, 0, true)
            .unwrap();
        assert!(hub.has_event_listener(dispatcher, "click").unwrap());
        drop(listener);
        // The weak reference is dead: pruned and not called.
        assert!(!hub.has_event_listener(dispatcher, "click").unwrap());
        let mut event = Event::new("click", false, false);
        hub.dispatch_event(dispatcher, &mut event).unwrap();
        assert_eq!(*calls.borrow(), 0);
    }

    #[test]
    fn strong_listener_kept_alive_by_registration() {
        let mut hub = DispatchHub::new();
        let dispatcher = hub.create_dispatcher();
        let calls = Rc::new(RefCell::new(0));
        let calls_clone = calls.clone();
        let listener = hub.create_listener(Box::new(move |_, _| {
            *calls_clone.borrow_mut() += 1;
        }));
        hub.add_event_listener(dispatcher, "click", &listener, false, 0, false)
            .unwrap();
        drop(listener);
        let mut event = Event::new("click", false, false);
        hub.dispatch_event(dispatcher, &mut event).unwrap();
        assert_eq!(*calls.borrow(), 1);
        assert!(hub.has_event_listener(dispatcher, "click").unwrap());
    }

    // -- nested and reentrant dispatch ---------------------------------------------------------------------

    #[test]
    fn nested_dispatch_of_new_event() {
        let mut hub = DispatchHub::new();
        let a = hub.create_dispatcher();
        let b = hub.create_dispatcher();
        let log = Rc::new(RefCell::new(Vec::new()));
        let b_listener = recording_listener(&mut hub, "b-listener", log.clone());
        hub.add_event_listener(b, "nested", &b_listener, false, 0, false)
            .unwrap();
        let a_listener = hub.create_listener({
            let log = log.clone();
            Box::new(move |context, _event| {
                log.borrow_mut().push("a-start".to_string());
                let mut nested = Event::new("nested", false, false);
                context.dispatch_event(b, &mut nested).unwrap();
                log.borrow_mut().push("a-end".to_string());
            })
        });
        hub.add_event_listener(a, "outer", &a_listener, false, 0, false)
            .unwrap();
        let mut event = Event::new("outer", false, false);
        hub.dispatch_event(a, &mut event).unwrap();
        assert_eq!(
            log.borrow().as_slice(),
            &["a-start", "b-listener:phase2", "a-end"]
        );
    }

    #[test]
    fn redispatch_same_event_object_is_not_guarded() {
        let mut hub = DispatchHub::new();
        let a = hub.create_dispatcher();
        let b = hub.create_dispatcher();
        let log = Rc::new(RefCell::new(Vec::new()));
        let b_listener = recording_listener(&mut hub, "b-listener", log.clone());
        hub.add_event_listener(b, "click", &b_listener, false, 0, false)
            .unwrap();
        let a_listener = hub.create_listener({
            let log = log.clone();
            Box::new(move |context, event| {
                log.borrow_mut().push("a-listener".to_string());
                // Re-dispatch the same event object on another
                // dispatcher; Ruffle does not guard against this.
                context.dispatch_event(b, event).unwrap();
            })
        });
        hub.add_event_listener(a, "click", &a_listener, false, 0, false)
            .unwrap();
        let mut event = Event::new("click", false, false);
        hub.dispatch_event(a, &mut event).unwrap();
        assert!(log.borrow().contains(&"b-listener:phase2".to_string()));
    }

    #[test]
    fn remove_unknown_listener_is_noop() {
        let mut hub = DispatchHub::new();
        let dispatcher = hub.create_dispatcher();
        let listener = hub.create_listener(Box::new(|_, _| {}));
        hub.add_event_listener(dispatcher, "click", &listener, false, 0, false)
            .unwrap();
        // Removing an unknown listener id changes nothing.
        hub.remove_event_listener(dispatcher, "click", 999, false)
            .unwrap();
        assert!(hub.has_event_listener(dispatcher, "click").unwrap());
    }

    #[test]
    fn registration_on_unknown_dispatcher_errors() {
        let mut hub = DispatchHub::new();
        let listener = hub.create_listener(Box::new(|_, _| {}));
        let err = hub
            .add_event_listener(999, "click", &listener, false, 0, false)
            .unwrap_err();
        assert_eq!(err, DispatchError::UnknownDispatcher(999));
        let err = hub
            .remove_event_listener(999, "click", 1, false)
            .unwrap_err();
        assert_eq!(err, DispatchError::UnknownDispatcher(999));
    }

    #[test]
    fn to_string_related_object_present() {
        let data = MouseEventData {
            related_object: Some(42),
            ..MouseEventData::default()
        };
        let event = Event::mouse("mouseOver", true, false, data);
        assert!(event.to_string().contains("relatedObject=42"));
    }

    #[test]
    fn will_trigger_after_removal() {
        let mut hub = DispatchHub::new();
        let (_grandparent, parent, child) = chain(&mut hub);
        let listener = hub.create_listener(Box::new(|_, _| {}));
        let listener_id = DispatchHub::listener_id(&listener);
        hub.add_event_listener(parent, "click", &listener, false, 0, false)
            .unwrap();
        assert!(hub.will_trigger(child, "click").unwrap());
        hub.remove_event_listener(parent, "click", listener_id, false)
            .unwrap();
        assert!(!hub.will_trigger(child, "click").unwrap());
    }
}
