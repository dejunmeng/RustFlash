//! Fine-grained state selectors and signals.
//!
//! `Selector` describes a pure projection of application state. `Signal`
//! caches the selected value and notifies subscribers only when `PartialEq`
//! says it changed. `SelectorBinding` connects such a signal to a keyed UI
//! node, allowing a Program to update that node without rebuilding the view.

use std::rc::Rc;

use crate::core::{DirtyFlags, NodeId, UiRoot};

/// A pure, shareable projection from `State` to `T`.
pub struct Selector<State, T> {
    select: Rc<dyn Fn(&State) -> T>,
}

impl<State, T> Clone for Selector<State, T> {
    fn clone(&self) -> Self {
        Self { select: self.select.clone() }
    }
}

impl<State, T> Selector<State, T> {
    pub fn new(select: impl Fn(&State) -> T + 'static) -> Self {
        Self { select: Rc::new(select) }
    }

    pub fn select(&self, state: &State) -> T {
        (self.select)(state)
    }
}

type Listener<T> = Box<dyn FnMut(&T)>;

/// A selected state value with change subscriptions.
///
/// The signal owns its last value. Calling [`Signal::update`] with unchanged
/// selected data does not notify listeners and does not invalidate UI.
pub struct Signal<State, T> {
    selector: Selector<State, T>,
    value: T,
    listeners: Vec<(usize, Listener<T>)>,
    next_listener: usize,
}

impl<State, T> Signal<State, T>
where
    T: PartialEq,
{
    pub fn new(state: &State, selector: Selector<State, T>) -> Self {
        let value = selector.select(state);
        Self {
            selector,
            value,
            listeners: Vec::new(),
            next_listener: 0,
        }
    }

    pub fn get(&self) -> &T {
        &self.value
    }

    /// Poll the selector. Returns true only when the selected value changed.
    pub fn update(&mut self, state: &State) -> bool {
        let next = self.selector.select(state);
        if next == self.value {
            return false;
        }
        self.value = next;
        for (_, listener) in &mut self.listeners {
            listener(&self.value);
        }
        true
    }

    /// Subscribe to changed selected values; returns an unsubscribe handle.
    pub fn subscribe(&mut self, listener: impl FnMut(&T) + 'static) -> usize {
        let id = self.next_listener;
        self.next_listener += 1;
        self.listeners.push((id, Box::new(listener)));
        id
    }

    pub fn unsubscribe(&mut self, id: usize) -> bool {
        let old_len = self.listeners.len();
        self.listeners.retain(|(candidate, _)| *candidate != id);
        old_len != self.listeners.len()
    }
}

pub type BindingId = usize;

/// Type-erased selector binding used by `Program`.
pub(crate) trait BindingOps<State> {
    /// Apply the selected value to its keyed node and return that node ID.
    fn poll(&mut self, state: &State, root: &mut UiRoot) -> Option<NodeId>;
}

pub(crate) struct SelectorBinding<State, T>
where
    T: PartialEq + Clone + 'static,
{
    key: String,
    signal: Signal<State, T>,
    apply: Box<dyn Fn(&mut UiRoot, NodeId, &T)>,
    applied_node: Option<NodeId>,
}

impl<State, T> SelectorBinding<State, T>
where
    T: PartialEq + Clone + 'static,
{
    pub(crate) fn new(
        key: impl Into<String>,
        state: &State,
        selector: Selector<State, T>,
        apply: impl Fn(&mut UiRoot, NodeId, &T) + 'static,
    ) -> Self {
        Self {
            key: key.into(),
            signal: Signal::new(state, selector),
            apply: Box::new(apply),
            applied_node: None,
        }
    }

    fn node_for_key(root: &UiRoot, key: &str) -> Option<NodeId> {
        root.tree.ids().into_iter().find(|id| {
            root.tree.node(*id).key.as_deref() == Some(key)
        })
    }
}

impl<State, T> BindingOps<State> for SelectorBinding<State, T>
where
    State: 'static,
    T: PartialEq + Clone + 'static,
{
    fn poll(&mut self, state: &State, root: &mut UiRoot) -> Option<NodeId> {
        let changed = self.signal.update(state);
        let node = Self::node_for_key(root, &self.key);
        if node != self.applied_node {
            // A keyed node may have been removed and later recreated. Apply
            // the current value again even when the selected scalar is equal.
            self.applied_node = None;
        }
        let Some(node) = node else {
            self.applied_node = None;
            return None;
        };
        if !changed && self.applied_node == Some(node) {
            return None;
        }
        let value = self.signal.get().clone();
        (self.apply)(root, node, &value);
        root.tree.node_mut(node).dirty.insert(
            DirtyFlags::PROPERTIES
                .union(DirtyFlags::MEASURE)
                .union(DirtyFlags::DISPLAY_LIST),
        );
        self.applied_node = Some(node);
        Some(node)
    }
}
