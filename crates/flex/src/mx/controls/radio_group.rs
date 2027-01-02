//! mx.controls.RadioButtonGroup：单选按钮组（非可视协调者）。
//!
//! 对齐 Flex SDK `mx.controls.RadioButtonGroup`：
//! - 默认组名 `radioGroup`（与 `RadioButton.groupName` 默认值一致）。
//! - `numRadioButtons`、`selection`（选中的 RadioButton 索引）、`selectedValue`。
//! - `enabled`：统一禁用/启用组内按钮。
//! - 组内互斥：选中一个成员自动取消同组其它成员（写入节点 `radio_checked` 标记）。
//!
//! 由于本 crate 的 `Component::on_event` 只持有 `BuildCtx`（不持有组件表），
//! 单选状态单源存放在 `Node.style_overrides`：
//! - `radio_group` → `StyleValue::Str(组名)`
//! - `radio_value` → `StyleValue::Str(value)`
//! - `radio_checked` → `StyleValue::Bool(是否选中)`
//! 各 `RadioButton` 在 `commit_properties` 中与节点同步，从而跨组件保持互斥。

use crate::core::{
    BuildCtx, Component, EdgeMetrics, LayoutCtx, NodeId, Size, StyleValue, Tree,
};

/// Flex `RadioButton.groupName` 默认值。
pub const DEFAULT_GROUP_NAME: &str = "radioGroup";
/// 节点样式覆盖键：组名。
pub const GROUP_KEY: &str = "radio_group";
/// 节点样式覆盖键：按钮值。
pub const VALUE_KEY: &str = "radio_value";
/// 节点样式覆盖键：选中态（单选组单一事实来源）。
pub const CHECKED_KEY: &str = "radio_checked";

/// 读取节点的单选组名。
pub fn group_of(tree: &Tree, id: NodeId) -> Option<&str> {
    match tree.node(id).style_overrides.get(GROUP_KEY) {
        Some(StyleValue::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

/// 读取节点的单选值。
pub fn value_of(tree: &Tree, id: NodeId) -> Option<&str> {
    match tree.node(id).style_overrides.get(VALUE_KEY) {
        Some(StyleValue::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

/// 读取节点的选中标记（无标记时回退 `node.selected`）。
pub fn checked_of(tree: &Tree, id: NodeId) -> Option<bool> {
    match tree.node(id).style_overrides.get(CHECKED_KEY) {
        Some(StyleValue::Bool(b)) => Some(*b),
        _ => None,
    }
}

/// 写入节点选中标记（同时同步 `node.selected`）。
pub fn set_checked(tree: &mut Tree, id: NodeId, checked: bool) {
    let n = tree.node_mut(id);
    n.style_overrides
        .insert(CHECKED_KEY.to_string(), StyleValue::Bool(checked));
    n.selected = checked;
    // 触发 RadioButton 的 commitProperties，使组件字段与节点状态同步。
    n.dirty.insert(crate::core::DirtyFlags::PROPERTIES);
}

/// 组内所有 RadioButton 节点（按树 id 排序）。
pub fn group_members(tree: &Tree, group: &str) -> Vec<NodeId> {
    let mut out = Vec::new();
    for id in tree.ids() {
        if !matches!(
            tree.node(id).class_name,
            "mx.controls.RadioButton" | "spark.components.RadioButton"
        ) {
            continue;
        }
        if group_of(tree, id) == Some(group) {
            out.push(id);
        }
    }
    out
}

/// 选中 `id` 并取消同组其它成员；返回被取消的成员数。
pub fn select_in_group(tree: &mut Tree, id: NodeId, group: &str) -> usize {
    let mut cleared = 0usize;
    for other in group_members(tree, group) {
        if other == id {
            continue;
        }
        if checked_of(tree, other).unwrap_or_else(|| tree.node(other).selected) {
            set_checked(tree, other, false);
            cleared += 1;
        }
    }
    set_checked(tree, id, true);
    cleared
}

/// 取消同组所有成员（`selectedValue = null`）。
pub fn clear_group(tree: &mut Tree, group: &str) -> usize {
    let mut cleared = 0usize;
    for other in group_members(tree, group) {
        if checked_of(tree, other).unwrap_or_else(|| tree.node(other).selected) {
            set_checked(tree, other, false);
            cleared += 1;
        }
    }
    cleared
}

/// `mx.controls.RadioButtonGroup`：非可视分组协调组件。
#[derive(Clone, Debug)]
pub struct RadioButtonGroup {
    pub group_name: String,
    /// 程序化选中的值（与树状态同步）。
    pub selected_value: Option<String>,
    /// 选中的成员在组内序号。
    pub selection_index: Option<usize>,
    pub enabled: bool,
    pub label_placement: String,
    pub num_radio_buttons: usize,
    pub changes: usize,
}

impl Default for RadioButtonGroup {
    fn default() -> Self {
        Self::new()
    }
}

impl RadioButtonGroup {
    pub fn new() -> Self {
        Self {
            group_name: DEFAULT_GROUP_NAME.to_string(),
            selected_value: None,
            selection_index: None,
            enabled: true,
            label_placement: "right".to_string(),
            num_radio_buttons: 0,
            changes: 0,
        }
    }
    pub fn with_group(mut self, group: impl Into<String>) -> Self {
        self.group_name = group.into();
        self
    }
    pub fn with_selected_value(mut self, value: impl Into<String>) -> Self {
        self.selected_value = Some(value.into());
        self
    }

    /// 组内第 `index` 个 RadioButton 节点。
    pub fn radio_button_at(&self, tree: &Tree, index: usize) -> Option<NodeId> {
        group_members(tree, &self.group_name)
            .get(index)
            .copied()
    }

    /// 选中组内第 `index` 个按钮。
    pub fn select_index(&mut self, tree: &mut Tree, index: usize) -> bool {
        let members = group_members(tree, &self.group_name);
        let Some(&id) = members.get(index) else {
            return false;
        };
        select_in_group(tree, id, &self.group_name);
        self.selection_index = Some(index);
        self.selected_value = value_of(tree, id).map(|s| s.to_string());
        self.changes += 1;
        true
    }

    /// 按 `selectedValue` 选中（对应 Flex 的 setter 行为）。
    pub fn select_value(&mut self, tree: &mut Tree, value: Option<&str>) -> bool {
        let members = group_members(tree, &self.group_name);
        self.selected_value = value.map(|s| s.to_string());
        let found = value.and_then(|v| {
            members
                .iter()
                .position(|&id| value_of(tree, id).unwrap_or("") == v)
        });
        match found {
            Some(idx) => {
                let id = members[idx];
                select_in_group(tree, id, &self.group_name);
                self.selection_index = Some(idx);
                self.changes += 1;
                true
            }
            None => {
                clear_group(tree, &self.group_name);
                self.selection_index = None;
                true
            }
        }
    }

    /// 从树同步（组内成员数、选中项、selectedValue）。
    pub fn sync_from_tree(&mut self, tree: &Tree) -> bool {
        let members = group_members(tree, &self.group_name);
        self.num_radio_buttons = members.len();
        let mut found: Option<(usize, Option<String>)> = None;
        for (i, &id) in members.iter().enumerate() {
            if checked_of(tree, id).unwrap_or_else(|| tree.node(id).selected) {
                found = Some((i, value_of(tree, id).map(|s| s.to_string())));
                break;
            }
        }
        let changed = match &found {
            Some((i, v)) => self.selection_index != Some(*i) || self.selected_value != *v,
            None => self.selection_index.is_some() || self.selected_value.is_some(),
        };
        if let Some((i, v)) = found {
            self.selection_index = Some(i);
            self.selected_value = v;
        } else {
            self.selection_index = None;
            self.selected_value = None;
        }
        changed
    }
}

impl Component for RadioButtonGroup {
    fn class_name(&self) -> &'static str {
        "mx.controls.RadioButtonGroup"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        // 非可视组件：记录组名到节点，供树检索。
        let n = ctx.tree.node_mut(id);
        n.style_overrides
            .insert(GROUP_KEY.to_string(), StyleValue::Str(self.group_name.clone()));
        n.visible = false;
        n.include_in_layout = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        // 若通过组setter设置了 selected_value（且尚未在树中体现），先作用到树。
        let _ = ctx
            .tree
            .node_mut(id)
            .style_overrides
            .insert(GROUP_KEY.to_string(), StyleValue::Str(self.group_name.clone()));
        if let Some(v) = self.selected_value.clone() {
            let members = group_members(ctx.tree, &self.group_name);
            let matches_current = members.iter().any(|&rid| {
                value_of(ctx.tree, rid).unwrap_or("") == v
                    && checked_of(ctx.tree, rid).unwrap_or_else(|| ctx.tree.node(rid).selected)
            });
            if !matches_current {
                let target = members.iter().copied().find(|&rid| {
                    value_of(ctx.tree, rid).unwrap_or("") == v
                });
                if let Some(tid) = target {
                    select_in_group(ctx.tree, tid, &self.group_name);
                    let idx = members.iter().position(|&rid| rid == tid);
                    self.selection_index = idx;
                }
            }
        }
        let _ = self.sync_from_tree(ctx.tree);
        if !self.enabled {
            // 统一禁用组内成员（写入节点标志，RadioButton 会同步）。
            for rid in group_members(ctx.tree, &self.group_name) {
                ctx.tree
                    .node_mut(rid)
                    .style_overrides
                    .insert("radio_group_enabled".to_string(), StyleValue::Bool(false));
            }
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
    }
    fn update_display_list(&mut self, _id: NodeId, _ctx: &mut LayoutCtx, _w: f32, _h: f32) {}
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Event, EventKind, UiRoot};

    #[test]
    fn radio_group_is_exclusive() {
        let mut root = UiRoot::new(300.0, 200.0);
        let a = root.mount(
            Some(Box::new(crate::mx::controls::RadioButton::new("A"))),
            None,
        );
        let b = root.mount(
            Some(Box::new(crate::mx::controls::RadioButton::new("B"))),
            None,
        );
        let c = root.mount(
            Some(Box::new(crate::mx::controls::RadioButton::new("C"))),
            None,
        );
        root.validate();
        // 点击 A → 选中 A。
        root.dispatch(Event::with_target(EventKind::Click, a));
        root.flush_events();
        root.validate();
        assert!(checked_of(&root.tree, a).unwrap());
        assert_eq!(root.tree.node(a).selected, true);
        // 点击 B → 取消 A，选中 B。
        root.dispatch(Event::with_target(EventKind::Click, b));
        root.flush_events();
        root.validate();
        assert!(!checked_of(&root.tree, a).unwrap());
        assert!(checked_of(&root.tree, b).unwrap());
        // 点击 C 再点击 A。
        root.dispatch(Event::with_target(EventKind::Click, c));
        root.flush_events();
        root.validate();
        root.dispatch(Event::with_target(EventKind::Click, a));
        root.flush_events();
        root.validate();
        assert!(checked_of(&root.tree, a).unwrap());
        assert!(!checked_of(&root.tree, c).unwrap());
        let rb = root
            .component(a)
            .and_then(|comp| comp.as_any())
            .and_then(|any| any.downcast_ref::<crate::mx::controls::RadioButton>())
            .unwrap();
        assert!(rb.selected);
        let rc = root
            .component(c)
            .and_then(|comp| comp.as_any())
            .and_then(|any| any.downcast_ref::<crate::mx::controls::RadioButton>())
            .unwrap();
        assert!(!rc.selected);
    }

    #[test]
    fn radio_group_component_reports_selection() {
        let mut root = UiRoot::new(300.0, 200.0);
        let g = root.mount(
            Some(Box::new(RadioButtonGroup::new().with_group("grp"))),
            None,
        );
        let a = root.mount(
            Some(Box::new(
                crate::mx::controls::RadioButton::new("A").with_group("grp").with_value("a"),
            )),
            None,
        );
        let b = root.mount(
            Some(Box::new(
                crate::mx::controls::RadioButton::new("B").with_group("grp").with_value("b"),
            )),
            None,
        );
        root.validate();
        assert_eq!(group_members(&root.tree, "grp"), vec![a, b]);
        // 点击 B → 组组件在下次 validate 时同步。
        root.dispatch(Event::with_target(EventKind::Click, b));
        root.flush_events();
        root.tree
            .node_mut(g)
            .dirty
            .insert(crate::core::DirtyFlags::PROPERTIES);
        root.validate();
        let comp = root
            .component(g)
            .and_then(|c| c.as_any())
            .and_then(|x| x.downcast_ref::<RadioButtonGroup>())
            .unwrap();
        assert_eq!(comp.selection_index, Some(1));
        assert_eq!(comp.selected_value.as_deref(), Some("b"));
        assert_eq!(comp.num_radio_buttons, 2);
    }
}
