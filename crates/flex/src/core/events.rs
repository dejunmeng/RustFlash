//! 非 AVM2 事件总线：事件类型、事件对象与队列。

use super::node::NodeId;
use super::types::Px;
use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EventKind {
    Click,
    DoubleClick,
    MouseDown,
    MouseMove,
    MouseUp,
    MouseOver,
    MouseOut,
    Change,
    FocusIn,
    FocusOut,
    EffectEnd,
    PropertyChange,
    Scroll,
    MenuItemClick,
    Show,
    Hide,
    Open,
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    pub target: Option<NodeId>,
    /// 指针事件相对目标节点的本地坐标（逻辑像素）。
    pub local_x: Px,
    pub local_y: Px,
    /// Pointer modifiers at the time of the event (used by grid selection).
    pub shift: bool,
    pub ctrl: bool,
    pub consumed: bool,
}

impl Event {
    pub fn new(kind: EventKind) -> Self {
        Self { kind, target: None, local_x: 0.0, local_y: 0.0, shift: false, ctrl: false, consumed: false }
    }
    pub fn with_target(kind: EventKind, target: NodeId) -> Self {
        Self { kind, target: Some(target), local_x: 0.0, local_y: 0.0, shift: false, ctrl: false, consumed: false }
    }
    /// 带目标节点与本地坐标的指针事件。
    pub fn with_pointer(kind: EventKind, target: NodeId, local_x: Px, local_y: Px) -> Self {
        Self::with_pointer_modifiers(kind, target, local_x, local_y, false, false)
    }
    /// 带目标节点、本地坐标和 Shift/Ctrl 修饰键的指针事件。
    pub fn with_pointer_modifiers(
        kind: EventKind,
        target: NodeId,
        local_x: Px,
        local_y: Px,
        shift: bool,
        ctrl: bool,
    ) -> Self {
        Self { kind, target: Some(target), local_x, local_y, shift, ctrl, consumed: false }
    }
    pub fn consume(&mut self) {
        self.consumed = true;
    }
}

#[derive(Default, Debug)]
pub struct EventQueue {
    queue: VecDeque<Event>,
}

impl EventQueue {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn push(&mut self, ev: Event) {
        self.queue.push_back(ev);
    }
    pub fn pop(&mut self) -> Option<Event> {
        self.queue.pop_front()
    }
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
    pub fn len(&self) -> usize {
        self.queue.len()
    }
    pub fn drain(&mut self) -> Vec<Event> {
        self.queue.drain(..).collect()
    }
    pub fn clear(&mut self) {
        self.queue.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_roundtrip_and_consume() {
        let mut q = EventQueue::new();
        q.push(Event::with_target(EventKind::Click, 3));
        q.push(Event::new(EventKind::FocusOut));
        assert_eq!(q.len(), 2);
        let mut first = q.pop().unwrap();
        assert_eq!(first.target, Some(3));
        first.consume();
        assert!(first.consumed);
        assert_eq!(q.pop().unwrap().kind, EventKind::FocusOut);
        assert!(q.is_empty());
    }
}
