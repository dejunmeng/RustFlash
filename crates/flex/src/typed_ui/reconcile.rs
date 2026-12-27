//! Keyed reconciliation for the typed UI tree.
//!
//! A view is a declarative description, so it is built into a temporary
//! `UiRoot` first. This module merges that description into the retained
//! `UiRoot`: matching keys keep their `NodeId`, components are updated in place
//! when possible, and unchanged nodes keep their layout caches and dirty state.
//! The temporary tree is only a diff source; it is never presented to a host.

use std::collections::{HashMap, HashSet};

use crate::core::{Component, DirtyFlags, Node, NodeId, Rect, Size, UiRoot};
use crate::mx::{
    Application, Button, Canvas, CheckBox, ColorPicker, ComboBox, ControlBar, DataGrid, Form,
    FormItem, HBox, Label, List, NumericStepper, Panel, RadioButton, Spacer, TextInput, Tile,
    TitleWindow, ToggleButtonBar, VBox, ViewStack, VRule,
};

use super::UiHandlers;

pub(super) struct ReconcileOutcome {
    /// Union of old/new rectangles which may have changed pixels.
    pub dirty_rect: Option<Rect>,
    /// A root resize or root class change needs a full present.
    pub full_repaint: bool,
    /// Retained node IDs to inspect again after `UiRoot::validate()`.
    pub changed_ids: Vec<NodeId>,
}

impl ReconcileOutcome {
    fn new() -> Self {
        Self {
            dirty_rect: None,
            full_repaint: false,
            changed_ids: Vec::new(),
        }
    }

    fn include(&mut self, rect: Rect) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        self.dirty_rect = Some(match self.dirty_rect {
            None => rect,
            Some(current) => {
                let x = current.x.min(rect.x);
                let y = current.y.min(rect.y);
                let right = (current.x + current.w).max(rect.x + rect.w);
                let bottom = (current.y + current.h).max(rect.y + rect.h);
                Rect::new(x, y, right - x, bottom - y)
            }
        });
    }

    fn changed(&mut self, id: NodeId) {
        if !self.changed_ids.contains(&id) {
            self.changed_ids.push(id);
        }
    }
}

/// Merge a freshly built declaration into the retained tree.
pub(super) fn reconcile<Message>(
    old: &mut UiRoot,
    new: &mut UiRoot,
    handlers: &mut UiHandlers<Message>,
) -> ReconcileOutcome {
    let mut outcome = ReconcileOutcome::new();
    let mut handler_pairs = Vec::new();
    if old.size != new.size {
        outcome.full_repaint = true;
        old.size = new.size;
        old.tree.node_mut(0).dirty.insert(DirtyFlags::ALL);
    }
    if old.tree.node(0).class_name != new.tree.node(0).class_name {
        outcome.full_repaint = true;
    }
    reconcile_node(old, new, 0, 0, &mut handler_pairs, &mut outcome);
    remap_collected(handlers, &handler_pairs);
    outcome
}

/// Collect a fresh-to-retained mapping when the declaration fingerprint is
/// unchanged. No node or component is mutated; this is used to refresh event
/// closures without paying for another layout pass.
pub(super) fn remap_equivalent<Message>(
    old: &UiRoot,
    new: &UiRoot,
    handlers: &mut UiHandlers<Message>,
) -> bool {
    fn collect_list(
        old: &UiRoot,
        new: &UiRoot,
        old_id: NodeId,
        new_id: NodeId,
        raw: bool,
        pairs: &mut Vec<(NodeId, NodeId)>,
    ) -> bool {
        let old_children: Vec<NodeId> = if raw {
            old.tree.node(old_id).raw_children.clone()
        } else {
            old.tree.node(old_id).children.clone()
        }
        .into_iter()
        .filter(|id| old.tree.node(*id).typed_element)
        .collect();
        let new_children: Vec<NodeId> = if raw {
            new.tree.node(new_id).raw_children.clone()
        } else {
            new.tree.node(new_id).children.clone()
        }
        .into_iter()
        .filter(|id| new.tree.node(*id).typed_element)
        .collect();
        if old_children.len() != new_children.len() {
            return false;
        }
        let mut used = HashSet::new();
        let mut matches = vec![None; new_children.len()];
        for (index, new_child) in new_children.iter().copied().enumerate() {
            let key = new.tree.node(new_child).key.clone();
            if let Some(key) = key {
                for old_child in &old_children {
                    if !used.contains(old_child)
                        && old.tree.node(*old_child).key.as_ref() == Some(&key)
                    {
                        matches[index] = Some(*old_child);
                        used.insert(*old_child);
                        break;
                    }
                }
            }
        }
        let old_unkeyed: Vec<NodeId> = old_children.iter().copied()
            .filter(|id| old.tree.node(*id).key.is_none()).collect();
        let mut ordinal = 0;
        for (index, new_child) in new_children.iter().copied().enumerate() {
            if matches[index].is_some() || new.tree.node(new_child).key.is_some() {
                continue;
            }
            if let Some(old_child) = old_unkeyed.get(ordinal).copied() {
                if !used.contains(&old_child) {
                    matches[index] = Some(old_child);
                    used.insert(old_child);
                }
            }
            ordinal += 1;
        }
        for (index, new_child) in new_children.iter().copied().enumerate() {
            let Some(old_child) = matches[index] else { return false };
            if !collect(old, new, old_child, new_child, pairs) {
                return false;
            }
        }
        true
    }

    fn collect(
        old: &UiRoot,
        new: &UiRoot,
        old_id: NodeId,
        new_id: NodeId,
        pairs: &mut Vec<(NodeId, NodeId)>,
    ) -> bool {
        pairs.push((new_id, old_id));
        collect_list(old, new, old_id, new_id, false, pairs)
            && collect_list(old, new, old_id, new_id, true, pairs)
    }

    let mut pairs = Vec::new();
    if !collect(old, new, 0, 0, &mut pairs) {
        return false;
    }
    remap_collected(handlers, &pairs);
    true
}

fn float_eq(a: f32, b: f32) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

fn size_eq(a: Size, b: Size) -> bool {
    float_eq(a.w, b.w) && float_eq(a.h, b.h)
}

/// Node derives PartialEq for ordinary code, but layout uses NaN for an
/// unspecified dimension. Reconciliation must treat two NaNs as the same
/// declaration value rather than invalidating every node on every view pass.
fn node_equivalent(a: &Node, b: &Node) -> bool {
    a.class_name == b.class_name
        && a.key == b.key
        && a.typed_element == b.typed_element
        && size_eq(a.explicit, b.explicit)
        && size_eq(a.percent, b.percent)
        && size_eq(a.measured, b.measured)
        && size_eq(a.min_size, b.min_size)
        && size_eq(a.max_size, b.max_size)
        && float_eq(a.pos.0, b.pos.0)
        && float_eq(a.pos.1, b.pos.1)
        && size_eq(a.actual, b.actual)
        && a.include_in_layout == b.include_in_layout
        && a.visible == b.visible
        && a.button_mode == b.button_mode
        && a.mouse_children == b.mouse_children
        && a.tab_enabled == b.tab_enabled
        && a.style_name == b.style_name
        && a.style_overrides == b.style_overrides
        && a.direction == b.direction
        && a.h_scroll == b.h_scroll
        && a.v_scroll == b.v_scroll
        && a.text == b.text
        && a.color == b.color
        && a.background_color == b.background_color
        && float_eq(a.background_alpha, b.background_alpha)
        && a.border_style == b.border_style
        && float_eq(a.corner_radius, b.corner_radius)
        && a.selected == b.selected
}

/// Copy node state except identity, relationships, and dirty flags. The fresh
/// tree has already been validated, so its geometry is also a useful diff
/// source; retained nodes are validated only when their flags say dirty.
fn copy_node(dst: &mut Node, src: &Node) {
    let parent = dst.parent;
    let children = dst.children.clone();
    let raw_children = dst.raw_children.clone();
    let alive = dst.alive;
    let dirty = dst.dirty;
    *dst = src.clone();
    dst.parent = parent;
    dst.children = children;
    dst.raw_children = raw_children;
    dst.alive = alive;
    dst.dirty = dirty;
}

fn mark_ancestors(root: &mut UiRoot, id: NodeId) {
    let mut current = root.tree.node(id).parent;
    while let Some(parent) = current {
        if !root.tree.is_alive(parent) {
            break;
        }
        root.tree.node_mut(parent).dirty.insert(
            DirtyFlags::MEASURE.union(DirtyFlags::SIZE).union(DirtyFlags::DISPLAY_LIST),
        );
        current = root.tree.node(parent).parent;
    }
}

/// Remap handlers only after the complete fresh-to-retained mapping is known.
/// Fresh and retained arenas can contain the same numeric IDs, so moving handlers
/// during traversal could overwrite a handler belonging to a different node.
fn remap_collected<Message>(handlers: &mut UiHandlers<Message>, pairs: &[(NodeId, NodeId)]) {
    let mapping: HashMap<NodeId, NodeId> = pairs
        .iter()
        .map(|(fresh, retained)| (*fresh, *retained))
        .collect();
    macro_rules! remap {
        ($field:ident) => {{
            let old = std::mem::take(&mut handlers.$field);
            for (fresh, handler) in old {
                if let Some(retained) = mapping.get(&fresh) {
                    handlers.$field.insert(*retained, handler);
                }
            }
        }};
    }
    remap!(clicks);
    remap!(drags);
    remap!(hovers);
    remap!(wheels);
    remap!(inputs);
}

macro_rules! copy_fields {
    ($old:ident, $new:ident, $ty:ty, $($field:ident),+ $(,)?) => {{
        if let (Some(old), Some(new)) = (
            $old.as_any_mut().and_then(|a| a.downcast_mut::<$ty>()),
            $new.as_any().and_then(|a| a.downcast_ref::<$ty>()),
        ) {
            $(old.$field = new.$field.clone();)+
            return true;
        }
    }};
}

/// Built-in components have concrete Rust types, so declaration fields can be
/// copied without discarding runtime fields such as `clicks`.
fn update_builtin(old: &mut Box<dyn Component>, new: &dyn Component) -> bool {
    copy_fields!(old, new, Label, text, font_size);
    copy_fields!(old, new, Button, label, font_size, padding_x, padding_y, action);
    copy_fields!(old, new, CheckBox, label, selected, font_size);
    copy_fields!(old, new, RadioButton, label, selected, font_size);
    copy_fields!(old, new, TextInput, text, prompt, multiline, font_size);
    copy_fields!(old, new, Application, direction, width, height, h_align, v_align);
    copy_fields!(old, new, VBox, v_gap, h_gap, h_align, v_align);
    copy_fields!(old, new, HBox, v_gap, h_gap, h_align, v_align);
    copy_fields!(old, new, Panel, title, header_height);
    copy_fields!(old, new, ComboBox, items, selected_index, font_size);
    copy_fields!(old, new, List, items, selected_index, row_height, font_size);
    copy_fields!(old, new, ToggleButtonBar, items, selected_index, font_size);
    copy_fields!(old, new, DataGrid, columns, rows, selected_row, row_height, col_width);
    copy_fields!(old, new, NumericStepper, value, minimum, maximum, step_size);
    copy_fields!(old, new, ColorPicker, selected_color);
    copy_fields!(old, new, FormItem, label);
    copy_fields!(old, new, TitleWindow, title, header_height);
    copy_fields!(old, new, Tile, columns, h_gap, v_gap);
    copy_fields!(old, new, ViewStack, selected_index);
    copy_fields!(old, new, ControlBar, horizontal);

    // These components currently have no declaration fields.
    if let (Some(_), Some(_)) = (
        old.as_any_mut().and_then(|a| a.downcast_mut::<Form>()),
        new.as_any().and_then(|a| a.downcast_ref::<Form>()),
    ) {
        return true;
    }
    if let (Some(_), Some(_)) = (
        old.as_any_mut().and_then(|a| a.downcast_mut::<Canvas>()),
        new.as_any().and_then(|a| a.downcast_ref::<Canvas>()),
    ) {
        return true;
    }
    if let (Some(_), Some(_)) = (
        old.as_any_mut().and_then(|a| a.downcast_mut::<Spacer>()),
        new.as_any().and_then(|a| a.downcast_ref::<Spacer>()),
    ) {
        return true;
    }
    if let (Some(_), Some(_)) = (
        old.as_any_mut().and_then(|a| a.downcast_mut::<VRule>()),
        new.as_any().and_then(|a| a.downcast_ref::<VRule>()),
    ) {
        return true;
    }

    // Custom components can opt into state-preserving updates explicitly.
    old.update_from(new)
}

fn reconcile_node(
    old: &mut UiRoot,
    new: &mut UiRoot,
    old_id: NodeId,
    new_id: NodeId,
    handler_pairs: &mut Vec<(NodeId, NodeId)>,
    outcome: &mut ReconcileOutcome,
) {
    if !old.tree.is_alive(old_id) || !new.tree.is_alive(new_id) {
        return;
    }
    handler_pairs.push((new_id, old_id));

    let old_rect = old.tree.local_rect(old_id);
    let new_rect = new.tree.local_rect(new_id);
    let old_dirty = old.tree.node(old_id).dirty;
    let changed = !node_equivalent(old.tree.node(old_id), new.tree.node(new_id))
        || !old_dirty.is_empty();
    if changed {
        outcome.include(old_rect);
        outcome.include(new_rect);
        outcome.changed(old_id);
    }

    // Move the ownership decision out of the match: when an in-place update
    // succeeds the old box is retained; otherwise the fresh box is installed.
    let replaced = match (old.take_component(old_id), new.take_component(new_id)) {
        (Some(mut old_component), Some(new_component)) => {
            if update_builtin(&mut old_component, new_component.as_ref()) {
                old.put_component(old_id, old_component);
                false
            } else {
                old.put_component(old_id, new_component);
                true
            }
        }
        (Some(_), None) => true,
        (None, Some(new_component)) => {
            old.put_component(old_id, new_component);
            true
        }
        (None, None) => false,
    };

    let source = new.tree.node(new_id).clone();
    copy_node(old.tree.node_mut(old_id), &source);
    if changed || replaced {
        old.tree.node_mut(old_id).dirty.insert(DirtyFlags::ALL);
        outcome.include(old_rect);
        outcome.include(new_rect);
        outcome.changed(old_id);
        mark_ancestors(old, old_id);
    }

    let structural_children = reconcile_list(
        old, new, old_id, new_id, false, replaced, handler_pairs, outcome,
    );
    let structural_raw = reconcile_list(
        old, new, old_id, new_id, true, replaced, handler_pairs, outcome,
    );
    if structural_children || structural_raw {
        outcome.include(old_rect);
        outcome.include(new_rect);
        outcome.changed(old_id);
        old.tree.node_mut(old_id).dirty.insert(
            DirtyFlags::MEASURE.union(DirtyFlags::SIZE).union(DirtyFlags::DISPLAY_LIST),
        );
        mark_ancestors(old, old_id);
    }
}

/// Reconcile one relationship list (`children` or `raw_children`). Keyed nodes
/// are matched first; unkeyed nodes use their position among unkeyed siblings.
fn reconcile_list(
    old: &mut UiRoot,
    new: &mut UiRoot,
    old_parent: NodeId,
    new_parent: NodeId,
    raw: bool,
    replace_internal: bool,
    handler_pairs: &mut Vec<(NodeId, NodeId)>,
    outcome: &mut ReconcileOutcome,
) -> bool {
    let old_ids = if raw {
        old.tree.node(old_parent).raw_children.clone()
    } else {
        old.tree.node(old_parent).children.clone()
    };
    let new_ids = if raw {
        new.tree.node(new_parent).raw_children.clone()
    } else {
        new.tree.node(new_parent).children.clone()
    };

    let mut matches = vec![None; new_ids.len()];
    let mut used = HashSet::new();

    // Keyed matching is deliberately independent of class: a keyed node may
    // change component type and still retain its NodeId while being replaced.
    for (index, new_id) in new_ids.iter().copied().enumerate() {
        let key = new.tree.node(new_id).key.clone();
        let Some(key) = key else { continue };
        let typed = new.tree.node(new_id).typed_element;
        for old_id in &old_ids {
            if used.contains(old_id) {
                continue;
            }
            let old_node = old.tree.node(*old_id);
            if (replace_internal && !old_node.typed_element)
                || old_node.typed_element != typed
                || old_node.key.as_ref() != Some(&key)
            {
                continue;
            }
            matches[index] = Some(*old_id);
            used.insert(*old_id);
            break;
        }
    }

    // Unkeyed matching follows the usual positional reconciliation rule.
    // If the component itself was replaced, its internal (non-typed) children
    // must come from the new component too; only explicitly declared children
    // are eligible for identity-preserving matches.
    for (index, new_id) in new_ids.iter().copied().enumerate() {
        if matches[index].is_some() || new.tree.node(new_id).key.is_some() {
            continue;
        }
        let typed = new.tree.node(new_id).typed_element;
        let ordinal = new_ids[..index]
            .iter()
            .filter(|id| {
                new.tree.node(**id).key.is_none()
                    && new.tree.node(**id).typed_element == typed
            })
            .count();
        // Compute candidates before removing used IDs. Otherwise each
        // unkeyed match would shift all following siblings by one position.
        let candidates: Vec<NodeId> = old_ids
            .iter()
            .copied()
            .filter(|id| {
                old.tree.node(*id).key.is_none()
                    && old.tree.node(*id).typed_element == typed
                    && (!replace_internal || old.tree.node(*id).typed_element)
            })
            .collect();
        if let Some(old_id) = candidates.get(ordinal).copied() {
            if !used.contains(&old_id) {
                matches[index] = Some(old_id);
                used.insert(old_id);
            }
        }
    }

    let mut structural = false;
    for old_id in &old_ids {
        if !used.contains(old_id) {
            outcome.include(old.tree.local_rect(*old_id));
            old.remove_subtree(*old_id);
            outcome.changed(*old_id);
            structural = true;
        }
    }

    let mut result = Vec::with_capacity(new_ids.len());
    for (index, new_id) in new_ids.iter().copied().enumerate() {
        if let Some(old_id) = matches[index] {
            reconcile_node(old, new, old_id, new_id, handler_pairs, outcome);
            result.push(old_id);
        } else {
            result.push(adopt_subtree(old, new, new_id, handler_pairs, outcome));
            structural = true;
        }
    }
    if old_ids != result {
        structural = true;
    }

    {
        let parent = old.tree.node_mut(old_parent);
        if raw {
            parent.raw_children = result.clone();
        } else {
            parent.children = result.clone();
        }
    }
    for child in result {
        old.tree.node_mut(child).parent = Some(old_parent);
    }

    if structural {
        outcome.include(old.tree.local_rect(old_parent));
        outcome.include(new.tree.local_rect(new_parent));
        outcome.changed(old_parent);
    }
    structural
}

/// Move a fresh subtree into the retained arena. New nodes receive fresh IDs;
/// existing matched nodes never go through this path.
fn adopt_subtree(
    old: &mut UiRoot,
    new: &mut UiRoot,
    new_id: NodeId,
    handler_pairs: &mut Vec<(NodeId, NodeId)>,
    outcome: &mut ReconcileOutcome,
) -> NodeId {
    let source = new.tree.node(new_id).clone();
    let old_id = old.tree.add_node(source.class_name);
    {
        let dst = old.tree.node_mut(old_id);
        *dst = source;
        dst.parent = None;
        dst.children.clear();
        dst.raw_children.clear();
        dst.alive = true;
        dst.dirty = DirtyFlags::ALL;
    }
    if let Some(component) = new.take_component(new_id) {
        old.put_component(old_id, component);
    }
    handler_pairs.push((new_id, old_id));
    outcome.include(new.tree.local_rect(new_id));
    outcome.changed(old_id);

    for raw in [false, true] {
        let children = if raw {
            new.tree.node(new_id).raw_children.clone()
        } else {
            new.tree.node(new_id).children.clone()
        };
        let mut adopted = Vec::with_capacity(children.len());
        for child in children {
            adopted.push(adopt_subtree(old, new, child, handler_pairs, outcome));
        }
        {
            let parent = old.tree.node_mut(old_id);
            if raw {
                parent.raw_children = adopted.clone();
            } else {
                parent.children = adopted.clone();
            }
        }
        for child in adopted {
            old.tree.node_mut(child).parent = Some(old_id);
        }
    }
    old_id
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typed_ui::ClickHandler;

    #[test]
    fn handler_remap_does_not_overwrite_overlapping_arena_ids() {
        let mut handlers = UiHandlers::new();
        handlers.clicks.insert(1, ClickHandler::Message("first"));
        handlers.clicks.insert(2, ClickHandler::Message("second"));

        // ID 2 is both a fresh source and a retained destination. A one-pass
        // in-place remap would lose the second handler here.
        remap_collected(&mut handlers, &[(1, 2), (2, 3)]);

        assert!(matches!(handlers.clicks.get(&2), Some(ClickHandler::Message("first"))));
        assert!(matches!(handlers.clicks.get(&3), Some(ClickHandler::Message("second"))));
        assert!(!handlers.clicks.contains_key(&1));
    }
}
