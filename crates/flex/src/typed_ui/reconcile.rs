//! Direct declaration-tree reconciliation for the typed UI.
//!
//! Instead of materializing a complete temporary `UiRoot` (and a fresh
//! `Box<dyn Component>` for every node) on each view pass, `view()` is lowered
//! to lightweight [`DeclNode`] values and diffed in place against the retained
//! tree. Components are updated only when their declaration actually changed,
//! and nodes whose declaration is unchanged keep their layout/dirty state.
//!
//! Keyed sibling matching uses `HashMap<&str, VecDeque<_>>` (O(N) instead of
//! scanning every old sibling for every new child).

use std::collections::{HashMap, VecDeque};

use crate::core::{Component, DirtyFlags, NodeId, Rect, Size, UiRoot};
use crate::mx::{
    Application, ApplicationControlBar, Button, Canvas, CheckBox, ColorPicker, ComboBox,
    ControlBar, DataGrid, Form, FormItem, HBox, Label, List, NumericStepper, Panel, RadioButton,
    Spacer, TextInput, Tile, TitleWindow, ToggleButtonBar, VBox, ViewStack, VRule,
};

use super::{apply_style, DeclKind, DeclNode, Style, UiHandlers};

pub(super) struct ReconcileOutcome {
    /// Union of old rectangles which may have changed pixels.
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

fn decl_class_name(kind: &DeclKind) -> &'static str {
    match kind {
        DeclKind::Application { .. } => "mx.core.Application",
        DeclKind::Text { .. } => "mx.controls.Label",
        DeclKind::Button { .. } => "mx.controls.Button",
        DeclKind::Checkbox { .. } => "mx.controls.CheckBox",
        DeclKind::Radio { .. } => "mx.controls.RadioButton",
        DeclKind::TextInput { multiline, .. } => {
            if *multiline {
                "mx.controls.TextArea"
            } else {
                "mx.controls.TextInput"
            }
        }
        DeclKind::Space => "mx.controls.Spacer",
        DeclKind::VBox { .. } => "mx.containers.VBox",
        DeclKind::HBox { .. } => "mx.containers.HBox",
        DeclKind::Panel { .. } => "mx.containers.Panel",
        DeclKind::VRuler => "mx.controls.VRule",
        DeclKind::ComboBox { .. } => "mx.controls.ComboBox",
        DeclKind::List { .. } => "mx.controls.List",
        DeclKind::ToggleButtonBar { .. } => "mx.controls.ToggleButtonBar",
        DeclKind::DataGrid { .. } => "mx.controls.DataGrid",
        DeclKind::NumericStepper { .. } => "mx.controls.NumericStepper",
        DeclKind::ColorPicker { .. } => "mx.controls.ColorPicker",
        DeclKind::Form => "mx.containers.Form",
        DeclKind::FormItem { .. } => "mx.containers.FormItem",
        DeclKind::TitleWindow { .. } => "mx.containers.TitleWindow",
        DeclKind::Tile { .. } => "mx.containers.Tile",
        DeclKind::Canvas => "mx.containers.Canvas",
        DeclKind::ViewStack { .. } => "mx.containers.ViewStack",
        DeclKind::ControlBar => "mx.containers.ControlBar",
        DeclKind::ApplicationControlBar => "mx.containers.ApplicationControlBar",
        DeclKind::Custom { component: Some(component) } => component.class_name(),
        DeclKind::Custom { component: None } => "mx.core.UIComponent",
    }
}

fn instantiate_component(kind: &mut DeclKind, style: &Style) -> Option<Box<dyn Component>> {
    let font = |default: f32| style.font_size.unwrap_or(default);
    match kind {
        DeclKind::Application { direction, width, height, h_align, v_align } => {
            let mut app = Application::new(*width, *height);
            if *direction == crate::core::BoxDirection::Horizontal {
                app = app.with_layout(crate::core::BoxDirection::Horizontal);
            }
            app = app.with_align(*h_align, *v_align);
            Some(Box::new(app))
        }
        DeclKind::Text { content } => Some(Box::new(
            Label::new(content.as_ref()).font_size(font(14.0)),
        )),
        DeclKind::Button { label } => {
            let mut b = Button::new(label.as_ref());
            b.font_size = font(12.0);
            Some(Box::new(b))
        }
        DeclKind::Checkbox { label, checked } => {
            let mut c = CheckBox::new(label.as_ref());
            c.selected = *checked;
            c.font_size = font(12.0);
            Some(Box::new(c))
        }
        DeclKind::Radio { label, selected } => {
            let mut r = RadioButton::new(label.as_ref());
            r.selected = *selected;
            r.font_size = font(12.0);
            Some(Box::new(r))
        }
        DeclKind::TextInput { text, prompt, multiline } => {
            let mut t = TextInput::new(*multiline);
            t.text = text.as_ref().to_string();
            t.prompt = prompt.as_ref().to_string();
            t.font_size = font(12.0);
            Some(Box::new(t))
        }
        DeclKind::Space => Some(Box::new(Spacer)),
        DeclKind::VBox { h_align, v_align } => {
            let mut vb = VBox::new();
            vb.h_align = *h_align;
            vb.v_align = *v_align;
            Some(Box::new(vb))
        }
        DeclKind::HBox { h_align, v_align } => {
            let mut hb = HBox::new();
            hb.h_align = *h_align;
            hb.v_align = *v_align;
            Some(Box::new(hb))
        }
        DeclKind::Panel { title } => Some(Box::new(Panel::new(title.as_ref()))),
        DeclKind::VRuler => Some(Box::new(VRule)),
        DeclKind::ComboBox { items, selected_index } => {
            let mut c = ComboBox::new();
            c.items = items.iter().map(|s| s.as_ref().to_string()).collect();
            c.selected_index = (*selected_index).min(c.items.len().saturating_sub(1));
            c.font_size = font(12.0);
            Some(Box::new(c))
        }
        DeclKind::List { items, selected_index } => {
            let mut l = List::new();
            l.items = items.iter().map(|s| s.as_ref().to_string()).collect();
            l.selected_index = selected_index.filter(|i| *i < l.items.len());
            l.font_size = font(12.0);
            Some(Box::new(l))
        }
        DeclKind::ToggleButtonBar { items, selected_index } => {
            let mut b = ToggleButtonBar::new();
            b.items = items.iter().map(|s| s.as_ref().to_string()).collect();
            b.selected_index = selected_index.filter(|i| *i < b.items.len());
            b.font_size = font(12.0);
            Some(Box::new(b))
        }
        DeclKind::DataGrid { columns, rows, selected_row } => {
            let mut g = DataGrid::new();
            g.columns = columns.iter().map(|s| s.as_ref().to_string()).collect();
            g.rows = rows
                .iter()
                .map(|r| r.iter().map(|s| s.as_ref().to_string()).collect())
                .collect();
            g.selected_row = selected_row.filter(|i| *i < g.rows.len());
            Some(Box::new(g))
        }
        DeclKind::NumericStepper { value, minimum, maximum, step_size } => {
            let mut s = NumericStepper::default();
            s.value = *value;
            s.minimum = *minimum;
            s.maximum = *maximum;
            s.step_size = *step_size;
            Some(Box::new(s))
        }
        DeclKind::ColorPicker { color } => {
            let mut p = ColorPicker::default();
            p.selected_color = *color;
            Some(Box::new(p))
        }
        DeclKind::Form => Some(Box::new(Form)),
        DeclKind::FormItem { label } => {
            let mut item = FormItem::new();
            item.label = label.as_ref().to_string();
            Some(Box::new(item))
        }
        DeclKind::TitleWindow { title } => {
            let mut w = TitleWindow::new();
            w.title = title.as_ref().to_string();
            Some(Box::new(w))
        }
        DeclKind::Tile { columns } => {
            let mut t = Tile::new();
            t.columns = (*columns).max(1);
            Some(Box::new(t))
        }
        DeclKind::Canvas => Some(Box::new(Canvas::new())),
        DeclKind::ViewStack { selected_index } => Some(Box::new(ViewStack {
            selected_index: *selected_index,
        })),
        DeclKind::ControlBar => Some(Box::new(ControlBar { horizontal: true })),
        DeclKind::ApplicationControlBar => Some(Box::new(ApplicationControlBar::new())),
        DeclKind::Custom { component } => component.take(),
    }
}

macro_rules! set_str {
    ($changed:ident, $old:expr, $new:expr) => {{
        let new = $new.as_ref();
        if $old.as_str() != new {
            $old = new.to_string();
            $changed = true;
        }
    }};
}

macro_rules! set_val {
    ($changed:ident, $old:expr, $new:expr) => {{
        if $old != $new {
            $old = $new;
            $changed = true;
        }
    }};
}

/// Copy declaration fields into an existing built-in component without
/// discarding runtime state such as click counters. Returns `Some(changed)`
/// when the component type matched, `None` when the caller must replace it.
fn update_builtin_fields(
    old: &mut dyn Component,
    kind: &DeclKind,
    style: &Style,
) -> Option<bool> {
    let mut changed = false;
    let font = |default: f32| style.font_size.unwrap_or(default);
    macro_rules! downcast {
        ($ty:ty) => {{
            match old.as_any_mut().and_then(|a| a.downcast_mut::<$ty>()) {
                Some(v) => v,
                None => return None,
            }
        }};
    }
    match kind {
        DeclKind::Application { direction, width, height, h_align, v_align } => {
            let v = downcast!(Application);
            set_val!(changed, v.direction, *direction);
            set_val!(changed, v.width, *width);
            set_val!(changed, v.height, *height);
            set_val!(changed, v.h_align, *h_align);
            set_val!(changed, v.v_align, *v_align);
        }
        DeclKind::Text { content } => {
            let v = downcast!(Label);
            set_str!(changed, v.text, content);
            set_val!(changed, v.font_size, font(14.0));
        }
        DeclKind::Button { label } => {
            let v = downcast!(Button);
            set_str!(changed, v.label, label);
            set_val!(changed, v.font_size, font(12.0));
        }
        DeclKind::Checkbox { label, checked } => {
            let v = downcast!(CheckBox);
            set_str!(changed, v.label, label);
            set_val!(changed, v.selected, *checked);
            set_val!(changed, v.font_size, font(12.0));
        }
        DeclKind::Radio { label, selected } => {
            let v = downcast!(RadioButton);
            set_str!(changed, v.label, label);
            set_val!(changed, v.selected, *selected);
            set_val!(changed, v.font_size, font(12.0));
        }
        DeclKind::TextInput { text, prompt, multiline } => {
            let v = downcast!(TextInput);
            set_val!(changed, v.multiline, *multiline);
            set_str!(changed, v.text, text);
            set_str!(changed, v.prompt, prompt);
            set_val!(changed, v.font_size, font(12.0));
        }
        DeclKind::Space => {
            if old.as_any_mut().and_then(|a| a.downcast_mut::<Spacer>()).is_none() {
                return None;
            }
        }
        DeclKind::VBox { h_align, v_align } => {
            let v = downcast!(VBox);
            let base = VBox::new();
            set_val!(changed, v.v_gap, base.v_gap);
            set_val!(changed, v.h_gap, base.h_gap);
            set_val!(changed, v.h_align, *h_align);
            set_val!(changed, v.v_align, *v_align);
        }
        DeclKind::HBox { h_align, v_align } => {
            let v = downcast!(HBox);
            let base = HBox::new();
            set_val!(changed, v.v_gap, base.v_gap);
            set_val!(changed, v.h_gap, base.h_gap);
            set_val!(changed, v.h_align, *h_align);
            set_val!(changed, v.v_align, *v_align);
        }
        DeclKind::Panel { title } => {
            let v = downcast!(Panel);
            set_str!(changed, v.title, title);
            set_val!(changed, v.header_height, Panel::new("").header_height);
        }
        DeclKind::VRuler => {
            if old.as_any_mut().and_then(|a| a.downcast_mut::<VRule>()).is_none() {
                return None;
            }
        }
        DeclKind::ComboBox { items, selected_index } => {
            let v = downcast!(ComboBox);
            let next_items: Vec<String> = items.iter().map(|s| s.as_ref().to_string()).collect();
            if v.items != next_items {
                v.items = next_items;
                changed = true;
            }
            let next_index = (*selected_index).min(v.items.len().saturating_sub(1));
            set_val!(changed, v.selected_index, next_index);
            set_val!(changed, v.font_size, font(12.0));
        }
        DeclKind::List { items, selected_index } => {
            let v = downcast!(List);
            let next_items: Vec<String> = items.iter().map(|s| s.as_ref().to_string()).collect();
            if v.items != next_items {
                v.items = next_items;
                changed = true;
            }
            let next_index = selected_index.filter(|i| *i < v.items.len());
            set_val!(changed, v.selected_index, next_index);
            set_val!(changed, v.row_height, List::new().row_height);
            set_val!(changed, v.font_size, font(12.0));
        }
        DeclKind::ToggleButtonBar { items, selected_index } => {
            let v = downcast!(ToggleButtonBar);
            let next_items: Vec<String> = items.iter().map(|s| s.as_ref().to_string()).collect();
            if v.items != next_items {
                v.items = next_items;
                changed = true;
            }
            let next_index = selected_index.filter(|i| *i < v.items.len());
            set_val!(changed, v.selected_index, next_index);
            set_val!(changed, v.font_size, font(12.0));
        }
        DeclKind::DataGrid { columns, rows, selected_row } => {
            let v = downcast!(DataGrid);
            let next_columns: Vec<String> = columns.iter().map(|s| s.as_ref().to_string()).collect();
            if v.columns != next_columns {
                v.columns = next_columns;
                changed = true;
            }
            let next_rows: Vec<Vec<String>> = rows
                .iter()
                .map(|r| r.iter().map(|s| s.as_ref().to_string()).collect())
                .collect();
            if v.rows != next_rows {
                v.rows = next_rows;
                changed = true;
            }
            let next_selected = selected_row.filter(|i| *i < v.rows.len());
            set_val!(changed, v.selected_row, next_selected);
            let base = DataGrid::new();
            set_val!(changed, v.row_height, base.row_height);
            set_val!(changed, v.col_width, base.col_width);
        }
        DeclKind::NumericStepper { value, minimum, maximum, step_size } => {
            let v = downcast!(NumericStepper);
            set_val!(changed, v.value, *value);
            set_val!(changed, v.minimum, *minimum);
            set_val!(changed, v.maximum, *maximum);
            set_val!(changed, v.step_size, *step_size);
        }
        DeclKind::ColorPicker { color } => {
            let v = downcast!(ColorPicker);
            set_val!(changed, v.selected_color, *color);
        }
        DeclKind::Form => {
            if old.as_any_mut().and_then(|a| a.downcast_mut::<Form>()).is_none() {
                return None;
            }
        }
        DeclKind::FormItem { label } => {
            let v = downcast!(FormItem);
            set_str!(changed, v.label, label);
        }
        DeclKind::TitleWindow { title } => {
            let v = downcast!(TitleWindow);
            set_str!(changed, v.title, title);
            set_val!(changed, v.header_height, TitleWindow::new().header_height);
        }
        DeclKind::Tile { columns } => {
            let v = downcast!(Tile);
            let base = Tile::new();
            set_val!(changed, v.columns, *columns);
            set_val!(changed, v.h_gap, base.h_gap);
            set_val!(changed, v.v_gap, base.v_gap);
        }
        DeclKind::Canvas => {
            if old.as_any_mut().and_then(|a| a.downcast_mut::<Canvas>()).is_none() {
                return None;
            }
        }
        DeclKind::ViewStack { selected_index } => {
            let v = downcast!(ViewStack);
            set_val!(changed, v.selected_index, *selected_index);
        }
        DeclKind::ControlBar => {
            let v = downcast!(ControlBar);
            set_val!(changed, v.horizontal, true);
        }
        DeclKind::ApplicationControlBar => {
            let v = downcast!(ApplicationControlBar);
            set_val!(changed, v.dock, true);
        }
        DeclKind::Custom { .. } => return None,
    }
    Some(changed)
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

/// Reset descendants' cached geometry and mark their layout dirty. Parent
/// measurement in this layout engine reads child `actual`; even an unchanged
/// child must be re-measured when its parent container itself changed.
fn invalidate_descendants_layout(root: &mut UiRoot, id: NodeId) {
    let mut stack: Vec<NodeId> = Vec::new();
    {
        let node = root.tree.node(id);
        stack.extend(node.children.iter().copied());
        stack.extend(node.raw_children.iter().copied());
    }
    while let Some(child) = stack.pop() {
        if !root.tree.is_alive(child) {
            continue;
        }
        let (children, raw) = {
            let n = root.tree.node_mut(child);
            n.actual = Size::default();
            n.dirty.insert(
                DirtyFlags::MEASURE
                    .union(DirtyFlags::SIZE)
                    .union(DirtyFlags::DISPLAY_LIST),
            );
            (n.children.clone(), n.raw_children.clone())
        };
        stack.extend(children);
        stack.extend(raw);
    }
}

fn attach_handlers<Message>(
    handlers: &mut UiHandlers<Message>,
    id: NodeId,
    click: Option<super::ClickHandler<Message>>,
    drag: Option<super::DragHandler<Message>>,
    hover: Option<super::HoverHandler<Message>>,
    wheel: Option<super::WheelHandler<Message>>,
    input: Option<super::InputHandler<Message>>,
) {
    if let Some(h) = click {
        handlers.clicks.insert(id, h);
    }
    if let Some(h) = drag {
        handlers.drags.insert(id, h);
    }
    if let Some(h) = hover {
        handlers.hovers.insert(id, h);
    }
    if let Some(h) = wheel {
        handlers.wheels.insert(id, h);
    }
    if let Some(h) = input {
        handlers.inputs.insert(id, h);
    }
}

/// Structural check used by the unchanged-view fast path. It verifies that the
/// retained typed tree still mirrors the declaration before handlers are
/// remapped without touching any component or node fields.
pub(super) fn structure_matches<Message>(
    root: &UiRoot,
    id: NodeId,
    decl: &DeclNode<Message>,
) -> bool {
    if !root.tree.is_alive(id) {
        return false;
    }
    let node = root.tree.node(id);
    if !node.typed_element
        || node.class_name != decl_class_name(&decl.kind)
        || node.declaration_hash != decl.local_hash
        || node.key.as_deref() != decl.key.as_deref()
    {
        return false;
    }
    let mut old_children = node
        .children
        .iter()
        .copied()
        .filter(|child| root.tree.node(*child).typed_element);
    for child in &decl.children {
        let Some(old) = old_children.next() else {
            return false;
        };
        if !structure_matches(root, old, child) {
            return false;
        }
    }
    old_children.next().is_none()
}

/// Consume a declaration and map its handlers onto the retained tree without
/// mutating nodes/components. Caller must have verified `structure_matches`.
pub(super) fn attach_decl_handlers<Message>(
    root: &UiRoot,
    id: NodeId,
    decl: DeclNode<Message>,
    handlers: &mut UiHandlers<Message>,
) -> bool {
    if !root.tree.is_alive(id) {
        return false;
    }
    let DeclNode { click, drag, hover, wheel, input, children, .. } = decl;
    attach_handlers(handlers, id, click, drag, hover, wheel, input);
    let mut old_children = root.tree.node(id).children.iter().copied().filter(|child| {
        root.tree.is_alive(*child) && root.tree.node(*child).typed_element
    });
    for child in children {
        let Some(old) = old_children.next() else {
            return false;
        };
        if !attach_decl_handlers(root, old, child, handlers) {
            return false;
        }
    }
    old_children.next().is_none()
}

fn create_from_decl<Message>(
    root: &mut UiRoot,
    decl: DeclNode<Message>,
    parent: Option<NodeId>,
    handlers: &mut UiHandlers<Message>,
    outcome: &mut ReconcileOutcome,
) -> NodeId {
    let DeclNode {
        key,
        mut kind,
        style,
        click,
        drag,
        hover,
        wheel,
        input,
        children,
        local_hash,
        has_input: _,
    } = decl;
    let comp = instantiate_component(&mut kind, &style);
    let id = root.mount(comp, parent);
    {
        let node = root.tree.node_mut(id);
        node.key = key.map(|k| k.into_owned());
        node.typed_element = true;
        node.declaration_hash = local_hash;
        node.dirty.insert(DirtyFlags::ALL);
    }
    apply_style(root, id, &style);
    attach_handlers(handlers, id, click, drag, hover, wheel, input);
    outcome.changed(id);
    for child in children {
        create_from_decl(root, child, Some(id), handlers, outcome);
    }
    id
}

pub(super) fn build_decl_root<Message>(
    width: f32,
    height: f32,
    decl: DeclNode<Message>,
    handlers: &mut UiHandlers<Message>,
) -> UiRoot {
    let mut root = UiRoot::new(width, height);
    let mut outcome = ReconcileOutcome::new();
    let id = create_from_decl(&mut root, decl, None, handlers, &mut outcome);
    debug_assert_eq!(id, 0);
    root
}

/// Reconcile one retained node against its declaration. Returns whether the
/// node (or its subtree) structurally changed.
fn has_internal_children(root: &UiRoot, id: NodeId) -> bool {
    let node = root.tree.node(id);
    node.children
        .iter()
        .chain(node.raw_children.iter())
        .any(|&child| root.tree.is_alive(child) && !root.tree.node(child).typed_element)
}

fn reconcile_node<Message>(
    root: &mut UiRoot,
    id: NodeId,
    decl: DeclNode<Message>,
    handlers: &mut UiHandlers<Message>,
    outcome: &mut ReconcileOutcome,
) -> bool {
    if !root.tree.is_alive(id) {
        return false;
    }
    let old_rect = root.tree.local_rect(id);
    let old_dirty = root.tree.node(id).dirty;
    let old_local_hash = root.tree.node(id).declaration_hash;
    let old_class = root.tree.node(id).class_name;
    let DeclNode {
        key,
        mut kind,
        style,
        click,
        drag,
        hover,
        wheel,
        input,
        children,
        local_hash,
        has_input: _,
    } = decl;
    let class_name = decl_class_name(&kind);
    let decl_changed = old_local_hash != local_hash;
    let mut component_changed = false;
    let mut reinitialized = false;
    let mut class_replaced = false;
    let mut preserve_layout = false;

    if old_class != class_name {
        class_replaced = true;
        if let Some(comp) = instantiate_component(&mut kind, &style) {
            root.replace_component_in_place(id, comp);
            reinitialized = true;
        } else {
            root.take_component(id);
            root.reinit_node(id);
            reinitialized = true;
        }
        component_changed = true;
        if id == 0 {
            outcome.full_repaint = true;
        }
    } else {
        match &mut kind {
            DeclKind::Custom { component: new_comp } => {
                if let Some(new_component) = new_comp.take() {
                    if let Some(mut old_component) = root.take_component(id) {
                        match old_component.update_from_with_status(new_component.as_ref()) {
                            Some(false) => {
                                // The declaration and all component-owned visual
                                // properties are unchanged. Keep the retained
                                // component and its display list untouched.
                                root.put_component(id, old_component);
                            }
                            Some(true) => {
                                root.put_component(id, old_component);
                                if has_internal_children(root, id) {
                                    // Preserve the legacy lifecycle for
                                    // components which own internal children.
                                    root.reinit_node(id);
                                    reinitialized = true;
                                } else {
                                    root.refresh_component_children(id);
                                    if has_internal_children(root, id) {
                                        // A property update created internal
                                        // children; rebuild them exactly once.
                                        root.reinit_node(id);
                                        reinitialized = true;
                                    } else {
                                        // No internal children: a visual update
                                        // must not reset the retained geometry.
                                        preserve_layout = true;
                                    }
                                }
                                component_changed = true;
                            }
                            None => {
                                root.replace_component_in_place(id, new_component);
                                reinitialized = true;
                                component_changed = true;
                            }
                        }
                    } else {
                        root.replace_component_in_place(id, new_component);
                        reinitialized = true;
                        component_changed = true;
                    }
                }
            }
            _ => {
                if let Some(mut old_component) = root.take_component(id) {
                    match update_builtin_fields(old_component.as_mut(), &kind, &style) {
                        Some(fields_changed) => {
                            root.put_component(id, old_component);
                            if fields_changed {
                                component_changed = true;
                            }
                        }
                        None => {
                            if let Some(comp) = instantiate_component(&mut kind, &style) {
                                root.replace_component_in_place(id, comp);
                                reinitialized = true;
                                component_changed = true;
                            } else {
                                root.put_component(id, old_component);
                            }
                        }
                    }
                } else if let Some(comp) = instantiate_component(&mut kind, &style) {
                    root.replace_component_in_place(id, comp);
                    reinitialized = true;
                    component_changed = true;
                } else {
                    component_changed = true;
                }
            }
        }
    }

    let preserve_layout = preserve_layout
        && !class_replaced
        && !decl_changed
        && (old_dirty.bits() & DirtyFlags::MEASURE.union(DirtyFlags::SIZE).bits() == 0);
    let needs_refresh = class_replaced
        || decl_changed
        || component_changed
        || !old_dirty.is_empty();
    if needs_refresh {
        if !reinitialized && !preserve_layout {
            root.reinit_node(id);
        }
        if !preserve_layout {
            apply_style(root, id, &style);
            invalidate_descendants_layout(root, id);
        }
        {
            let node = root.tree.node_mut(id);
            node.key = key.map(|k| k.into_owned());
            node.typed_element = true;
            node.declaration_hash = local_hash;
            if preserve_layout {
                node.dirty.insert(DirtyFlags::DISPLAY_LIST);
            } else {
                node.dirty.insert(DirtyFlags::ALL);
            }
        }
        outcome.include(old_rect);
        outcome.changed(id);
        if !preserve_layout {
            mark_ancestors(root, id);
        }
    }

    attach_handlers(handlers, id, click, drag, hover, wheel, input);
    let structural = reconcile_children(root, id, children, handlers, outcome);
    structural
}

/// Match declaration children against the retained node's typed children and
/// reconcile, adopt, or remove them. Internal component-created children are
/// preserved in place ahead of the typed children.
fn reconcile_children<Message>(
    root: &mut UiRoot,
    parent: NodeId,
    children: Vec<DeclNode<Message>>,
    handlers: &mut UiHandlers<Message>,
    outcome: &mut ReconcileOutcome,
) -> bool {
    let (old_all, old_typed): (Vec<NodeId>, Vec<NodeId>) = {
        let node = root.tree.node(parent);
        let typed: Vec<NodeId> = node
            .children
            .iter()
            .copied()
            .filter(|c| root.tree.is_alive(*c) && root.tree.node(*c).typed_element)
            .collect();
        (node.children.clone(), typed)
    };
    if children.is_empty() && old_typed.is_empty() {
        return false;
    }

    let mut matches: Vec<Option<NodeId>> = vec![None; children.len()];
    let mut used = vec![false; old_typed.len()];
    {
        let mut keyed: HashMap<&str, VecDeque<usize>> = HashMap::new();
        for (index, old_id) in old_typed.iter().copied().enumerate() {
            if let Some(key) = root.tree.node(old_id).key.as_deref() {
                keyed.entry(key).or_default().push_back(index);
            }
        }
        for (new_index, decl) in children.iter().enumerate() {
            let Some(key) = decl.key.as_deref() else { continue };
            if let Some(queue) = keyed.get_mut(key) {
                if let Some(old_index) = queue.pop_front() {
                    used[old_index] = true;
                    matches[new_index] = Some(old_typed[old_index]);
                }
            }
        }
    }
    let old_unkeyed: Vec<usize> = old_typed
        .iter()
        .enumerate()
        .filter(|(_, id)| root.tree.node(**id).key.is_none())
        .map(|(i, _)| i)
        .collect();
    let mut ordinal = 0usize;
    for (new_index, decl) in children.iter().enumerate() {
        if matches[new_index].is_some() || decl.key.is_some() {
            continue;
        }
        if let Some(old_index) = old_unkeyed.get(ordinal).copied() {
            if !used[old_index] {
                used[old_index] = true;
                matches[new_index] = Some(old_typed[old_index]);
            }
        }
        ordinal += 1;
    }

    let mut structural = false;
    for (old_index, old_id) in old_typed.iter().copied().enumerate() {
        if !used[old_index] {
            outcome.include(root.tree.local_rect(old_id));
            root.remove_subtree(old_id);
            outcome.changed(old_id);
            structural = true;
        }
    }

    let mut result = Vec::with_capacity(children.len());
    for (index, decl) in children.into_iter().enumerate() {
        if let Some(old_id) = matches[index] {
            let child_structural = reconcile_node(root, old_id, decl, handlers, outcome);
            structural |= child_structural;
            result.push(old_id);
        } else {
            let new_id = create_from_decl(root, decl, Some(parent), handlers, outcome);
            result.push(new_id);
            structural = true;
        }
    }
    let old_typed_order: Vec<NodeId> = old_typed.iter().copied().filter(|id| root.tree.is_alive(*id)).collect();
    if old_typed_order != result {
        structural = true;
    }
    if structural || old_all.iter().filter(|id| root.tree.is_alive(**id)).count() != old_all.len() {
        // Preserve internal children order and place reconciled typed children
        // after them. New nodes mounted above were appended to `children` by
        // mount(), so rebuild the parent list deterministically.
        let mut next_children = Vec::new();
        for id in old_all {
            if root.tree.is_alive(id) && !root.tree.node(id).typed_element {
                next_children.push(id);
            }
        }
        for id in &result {
            if root.tree.is_alive(*id) {
                root.tree.node_mut(*id).parent = Some(parent);
                next_children.push(*id);
            }
        }
        root.tree.node_mut(parent).children = next_children;
        root.tree.node_mut(parent).dirty.insert(
            DirtyFlags::MEASURE.union(DirtyFlags::SIZE).union(DirtyFlags::DISPLAY_LIST),
        );
        outcome.changed(parent);
        outcome.include(root.tree.local_rect(parent));
        mark_ancestors(root, parent);
        structural = true;
    }
    structural
}

/// Merge a declaration tree directly into the retained tree.
pub(super) fn reconcile_decl<Message>(
    root: &mut UiRoot,
    decl: DeclNode<Message>,
    handlers: &mut UiHandlers<Message>,
) -> ReconcileOutcome {
    let mut outcome = ReconcileOutcome::new();
    if let DeclKind::Application { width, height, .. } = &decl.kind {
        let size = Size::new(*width, *height);
        if root.size != size {
            outcome.full_repaint = true;
            root.size = size;
            root.tree.node_mut(0).dirty.insert(DirtyFlags::ALL);
        }
    }
    if root.tree.node(0).class_name != decl_class_name(&decl.kind) {
        outcome.full_repaint = true;
    }
    let _ = reconcile_node(root, 0, decl, handlers, &mut outcome);
    if root.tree.node(0).dirty.contains(DirtyFlags::ALL)
        && outcome.changed_ids.contains(&0)
    {
        outcome.include(root.tree.local_rect(0));
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Node;

    #[test]
    fn keyed_matching_uses_hash_map_and_preserves_duplicate_order() {
        // Pure ordering check independent of UiRoot: the helper logic mirrors
        // reconcile_children's keyed lookup.
        let mut keyed: HashMap<&str, VecDeque<usize>> = HashMap::new();
        for (index, key) in ["a", "b", "a"].iter().enumerate() {
            keyed.entry(key).or_default().push_back(index);
        }
        assert_eq!(keyed.get_mut("a").unwrap().pop_front(), Some(0));
        assert_eq!(keyed.get_mut("a").unwrap().pop_front(), Some(2));
    }

    #[test]
    fn reinit_node_preserves_typed_children() {
        let mut root = UiRoot::new(300.0, 200.0);
        let parent = root.mount(Some(Box::new(VBox::new())), None);
        let child = root.mount(Some(Box::new(Label::new("child"))), Some(parent));
        root.tree.node_mut(child).typed_element = true;
        root.reinit_node(parent);
        let n = root.tree.node(parent);
        assert!(n.children.contains(&child));
        assert_eq!(n.typed_element, false);
        let _ = Node::new("test");
    }
}
