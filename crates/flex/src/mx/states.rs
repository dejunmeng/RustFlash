//! mx.states.*：Flex 状态（State / Override）族。
//!
//! 对齐 Flex 4 `mx.states.State`：
//! - `name`（默认 `"default"`；`normal` 状态即 `basedOn = null`）。
//! - `basedOn`：基础状态名。
//! - `overrides`：`SetProperty` / `SetStyle` / `SetEventHandler` / `AddChild` /
//!   `RemoveChild` / `AddItems` / `RemoveItems`。
//! - `Transition`：`fromState`/`toState`（`"*"` 通配）、`duration`、`effect`。
//!
//! 状态应用在节点树上体现为 `Node.style_overrides` 写入与 `class_name`
//! 级别的属性覆盖表；`State::apply_to(map)` 提供纯数据结构层面的覆盖合并。

use crate::core::{DirtyFlags, Event, EventKind, NodeId, StyleValue, Tree};

/// 单个状态覆盖项种类。
#[derive(Clone, Debug, PartialEq)]
pub enum OverrideKind {
    SetProperty { name: String, value: String },
    SetStyle { name: String, value: String },
    SetEventHandler { name: String, handler: String },
    AddChild { position: Option<usize>, relative_to: Option<String> },
    RemoveChild,
    AddItems { items: Vec<String> },
    RemoveItems { items: Vec<String> },
}

/// 状态覆盖项（对应 `mx.states.OverrideBase` 子类）。
#[derive(Clone, Debug, PartialEq)]
pub struct StateOverride {
    /// `target`：目标节点 id（`None` 表示 document）。
    pub target: Option<NodeId>,
    /// 文档中的 `target` 字符串（未解析前的 id 名）。
    pub target_name: Option<String>,
    pub kind: OverrideKind,
    /// `isDummy`：用于占位（如 `AddChild` 会创建假子节点）。
    pub is_dummy: bool,
}

impl StateOverride {
    pub fn new(kind: OverrideKind) -> Self {
        Self {
            target: None,
            target_name: None,
            kind,
            is_dummy: false,
        }
    }
    pub fn with_target(mut self, target: NodeId) -> Self {
        self.target = Some(target);
        self
    }
    pub fn with_target_name(mut self, name: impl Into<String>) -> Self {
        self.target_name = Some(name.into());
        self
    }
    pub fn set_property(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self::new(OverrideKind::SetProperty { name: name.into(), value: value.into() })
    }
    pub fn set_style(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self::new(OverrideKind::SetStyle { name: name.into(), value: value.into() })
    }
    pub fn set_event_handler(name: impl Into<String>, handler: impl Into<String>) -> Self {
        Self::new(OverrideKind::SetEventHandler { name: name.into(), handler: handler.into() })
    }
    pub fn add_child(position: Option<usize>, relative_to: Option<String>) -> Self {
        Self::new(OverrideKind::AddChild { position, relative_to })
    }
    pub fn remove_child() -> Self {
        Self::new(OverrideKind::RemoveChild)
    }
    pub fn add_items<I, S>(items: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self::new(OverrideKind::AddItems { items: items.into_iter().map(Into::into).collect() })
    }
    pub fn remove_items<I, S>(items: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self::new(OverrideKind::RemoveItems { items: items.into_iter().map(Into::into).collect() })
    }
}

/// `mx.states.State`。
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub name: String,
    pub based_on: Option<String>,
    pub overrides: Vec<StateOverride>,
    /// `stateGroups`：状态组集合（Flex 4.5+）。
    pub state_groups: Vec<String>,
}

impl Default for State {
    fn default() -> Self {
        Self::new("default")
    }
}

impl State {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            based_on: None,
            overrides: Vec::new(),
            state_groups: Vec::new(),
        }
    }
    pub fn normal() -> Self {
        Self::new("normal")
    }
    pub fn with_based_on(mut self, based: impl Into<String>) -> Self {
        self.based_on = Some(based.into());
        self
    }
    pub fn with_override(mut self, o: StateOverride) -> Self {
        self.overrides.push(o);
        self
    }
    pub fn with_overrides(mut self, overrides: Vec<StateOverride>) -> Self {
        self.overrides.extend(overrides);
        self
    }
    /// 该状态是否由 `other_name` 派生（含本身）。
    pub fn derives_from(&self, other_name: &str) -> bool {
        self.based_on.as_deref() == Some(other_name)
    }
    /// 查找针对某节点属性的 `SetProperty` 覆盖值（返回最后一个命中）。
    pub fn property_for(&self, target: Option<NodeId>, name: &str) -> Option<&str> {
        self.overrides.iter().rev().find_map(|o| match &o.kind {
            OverrideKind::SetProperty { name: n, value } if n == name && o.target == target => {
                Some(value.as_str())
            }
            _ => None,
        })
    }
    /// 查找针对某节点样式的 `SetStyle` 覆盖值。
    pub fn style_for(&self, target: Option<NodeId>, name: &str) -> Option<&str> {
        self.overrides.iter().rev().find_map(|o| match &o.kind {
            OverrideKind::SetStyle { name: n, value } if n == name && o.target == target => {
                Some(value.as_str())
            }
            _ => None,
        })
    }
    /// 是否移除某节点（`RemoveChild` 覆盖目标名或 id 匹配）。
    pub fn removes_child(&self, target_name: &str, target: Option<NodeId>) -> bool {
        self.overrides.iter().any(|o| {
            if !matches!(o.kind, OverrideKind::RemoveChild) {
                return false;
            }
            match (o.target, target) {
                (Some(a), Some(b)) => a == b,
                (Some(_), _) => false,
                _ => o.target_name.as_deref() == Some(target_name),
            }
        })
    }
    /// 应用到属性表（按覆盖顺序写入）。
    pub fn apply_to(&self, props: &mut std::collections::HashMap<String, String>) {
        for o in &self.overrides {
            match &o.kind {
                OverrideKind::SetProperty { name, value }
                | OverrideKind::SetStyle { name, value } => {
                    props.insert(name.clone(), value.clone());
                }
                _ => {}
            }
        }
    }
}

/// `mx.states.Transition`。
#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    pub from_state: String,
    pub to_state: String,
    pub duration: f64,
    pub effect: Option<crate::mx::effects::Effect>,
    pub interpolation_data: Vec<(String, String)>,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            from_state: "*".to_string(),
            to_state: "*".to_string(),
            duration: 500.0,
            effect: None,
            interpolation_data: Vec::new(),
        }
    }
}

impl Transition {
    pub fn new(from_state: impl Into<String>, to_state: impl Into<String>) -> Self {
        Self {
            from_state: from_state.into(),
            to_state: to_state.into(),
            ..Default::default()
        }
    }
    pub fn matches(&self, from: &str, to: &str) -> bool {
        (self.from_state == "*" || self.from_state == from)
            && (self.to_state == "*" || self.to_state == to)
    }
}

/// 状态集（`mx.core.State` 容器 / `states` 数组）。
#[derive(Clone, Debug, Default)]
pub struct StateList {
    pub states: Vec<State>,
    pub transitions: Vec<Transition>,
    /// 当前状态名（默认 `"default"`）。
    pub current_state: String,
}

impl StateList {
    pub fn new() -> Self {
        Self {
            states: vec![State::default()],
            transitions: Vec::new(),
            current_state: "default".to_string(),
        }
    }
    pub fn add_state(&mut self, s: State) {
        if let Some(existing) = self.states.iter_mut().find(|x| x.name == s.name) {
            *existing = s;
        } else {
            self.states.push(s);
        }
    }
    pub fn state(&self, name: &str) -> Option<&State> {
        self.states.iter().find(|s| s.name == name)
    }
    pub fn state_names(&self) -> Vec<&str> {
        self.states.iter().map(|s| s.name.as_str()).collect()
    }
    /// 切换状态（返回是否成功；不存在时保持原状态并返回 false）。
    pub fn set_state(&mut self, name: &str) -> bool {
        if self.states.iter().any(|s| s.name == name) {
            self.current_state = name.to_string();
            true
        } else {
            false
        }
    }
    /// 找到匹配当前切换的过渡（优先精确匹配，其次通配）。
    pub fn transition_for(&self, from: &str, to: &str) -> Option<&Transition> {
        self.transitions
            .iter()
            .find(|t| t.from_state == from && t.to_state == to)
            .or_else(|| self.transitions.iter().find(|t| t.matches(from, to)))
    }
    /// 当前状态与基础状态的属性合并结果（沿 `basedOn` 链从基到派生）。
    pub fn effective_properties(&self) -> std::collections::HashMap<String, String> {
        let mut chain: Vec<&State> = Vec::new();
        let mut cur = self.state(&self.current_state);
        while let Some(s) = cur {
            chain.push(s);
            cur = s.based_on.as_deref().and_then(|b| self.state(b));
        }
        chain.reverse();
        let mut props = std::collections::HashMap::new();
        for s in chain {
            s.apply_to(&mut props);
        }
        props
    }
}

/// 组件的状态宿主：`states`/`currentState` 与提交时的状态切换逻辑。
///
/// `Application`/`Container` 以及 Spark 容器各自持有一个 `StateHost`，
/// 在 `commit_properties` 中调用 [`StateHost::commit`] 把当前状态的覆盖
/// 应用到节点树并派发 `PropertyChange` 事件。
#[derive(Clone, Debug)]
pub struct StateHost {
    pub list: StateList,
    pub applied: String,
    pub changes: usize,
    pub transition_count: usize,
    pub last_transition: Option<Transition>,
}

impl Default for StateHost {
    fn default() -> Self {
        Self::new()
    }
}

impl StateHost {
    pub fn new() -> Self {
        Self {
            list: StateList::new(),
            applied: "default".to_string(),
            changes: 0,
            transition_count: 0,
            last_transition: None,
        }
    }
    pub fn with_state(mut self, s: State) -> Self {
        self.list.add_state(s);
        self
    }
    pub fn with_transition(mut self, t: Transition) -> Self {
        self.list.transitions.push(t);
        self
    }
    /// 切换当前状态（状态不存在时返回 false 并保持原状态）。
    pub fn set_state(&mut self, name: &str) -> bool {
        self.list.set_state(name)
    }
    pub fn current(&self) -> &str {
        &self.list.current_state
    }
    /// 把 `current_state` 的覆盖应用到树并触发过渡记录；返回是否发生切换。
    pub fn commit(&mut self, tree: &mut Tree, doc: NodeId, events: &mut Vec<Event>) -> bool {
        if self.applied == self.list.current_state {
            return false;
        }
        let from = self.applied.clone();
        let to = self.list.current_state.clone();
        apply_state(tree, doc, &self.list, &to);
        if let Some(t) = self.list.transition_for(&from, &to) {
            self.last_transition = Some(t.clone());
            self.transition_count += 1;
        }
        self.applied = to;
        self.changes += 1;
        events.push(Event::with_target(EventKind::PropertyChange, doc));
        true
    }
}

/// 解析覆盖目标：显式 `target` 优先，否则按 `target_name` 匹配 `Node.key`
///（MXML 的 `id` 会写入 `Node.key`），都没有时落到文档根。
pub fn resolve_target(tree: &Tree, doc: NodeId, o: &StateOverride) -> Option<NodeId> {
    if let Some(t) = o.target {
        return tree.is_alive(t).then_some(t);
    }
    if let Some(name) = &o.target_name {
        return tree
            .ids()
            .into_iter()
            .find(|id| tree.is_alive(*id) && tree.node(*id).key.as_deref() == Some(name.as_str()));
    }
    Some(doc)
}

fn parse_style_value(v: &str) -> StyleValue {
    match v.trim() {
        "true" => StyleValue::Bool(true),
        "false" => StyleValue::Bool(false),
        t if !t.is_empty() => match t.parse::<f32>() {
            Ok(n) => StyleValue::Number(n),
            Err(_) => StyleValue::Str(v.to_string()),
        },
        _ => StyleValue::Str(v.to_string()),
    }
}

/// 把单条属性/样式覆盖写到节点上（`text`/`visible`/`width`/`height`/`x`/`y`
/// 走节点字段，其余写入 `style_overrides`）。
pub fn apply_property(tree: &mut Tree, target: NodeId, name: &str, value: &str) {
    if !tree.is_alive(target) {
        return;
    }
    match name {
        "text" | "label" => {
            tree.node_mut(target).text = value.to_string();
        }
        "visible" => {
            tree.node_mut(target).visible = value.trim() != "false";
        }
        "width" | "height" => {
            let n = tree.node_mut(target);
            if let Ok(v) = value.trim().parse::<f32>() {
                if name == "width" {
                    n.explicit.w = v;
                } else {
                    n.explicit.h = v;
                }
                n.dirty.insert(DirtyFlags::MEASURE);
            }
        }
        "x" | "y" => {
            let n = tree.node_mut(target);
            if let Ok(v) = value.trim().parse::<f32>() {
                if name == "x" {
                    n.pos.0 = v;
                } else {
                    n.pos.1 = v;
                }
                n.dirty.insert(DirtyFlags::DISPLAY_LIST);
            }
        }
        _ => {
            let sv = parse_style_value(value);
            let n = tree.node_mut(target);
            n.style_overrides.insert(name.to_string(), sv);
            n.dirty.insert(DirtyFlags::DISPLAY_LIST);
        }
    }
}

/// 把指定状态（沿 `basedOn` 链从基到派生）的覆盖应用到节点树，返回应用条数。
pub fn apply_state(tree: &mut Tree, doc: NodeId, list: &StateList, state_name: &str) -> usize {
    let mut chain: Vec<&State> = Vec::new();
    let mut cur = list.state(state_name);
    let mut guard = 0;
    while let Some(st) = cur {
        chain.push(st);
        cur = st.based_on.as_deref().and_then(|b| list.state(b));
        guard += 1;
        if guard > 64 {
            break;
        }
    }
    chain.reverse();
    let mut touched = 0usize;
    for st in chain {
        for o in &st.overrides {
            let Some(t) = resolve_target(tree, doc, o) else {
                continue;
            };
            match &o.kind {
                OverrideKind::SetProperty { name, value }
                | OverrideKind::SetStyle { name, value } => {
                    apply_property(tree, t, name, value);
                    touched += 1;
                }
                OverrideKind::SetEventHandler { name, handler } => {
                    let n = tree.node_mut(t);
                    n.style_overrides
                        .insert(format!("handler:{name}"), StyleValue::Str(handler.clone()));
                    touched += 1;
                }
                OverrideKind::RemoveChild => {
                    tree.node_mut(t).visible = false;
                    touched += 1;
                }
                OverrideKind::AddChild { .. } => {
                    tree.node_mut(t).visible = true;
                    touched += 1;
                }
                OverrideKind::AddItems { items } | OverrideKind::RemoveItems { items } => {
                    let n = tree.node_mut(t);
                    n.style_overrides.insert(
                        "items".to_string(),
                        StyleValue::Str(items.join("\n")),
                    );
                    touched += 1;
                }
            }
        }
    }
    touched
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_overrides_merge_along_based_on() {
        let mut list = StateList::new();
        let base = State::new("base")
            .with_override(StateOverride::set_property("width", "100"))
            .with_override(StateOverride::set_style("color", "red"));
        let derived = State::new("derived")
            .with_based_on("base")
            .with_override(StateOverride::set_property("width", "200"));
        list.add_state(base);
        list.add_state(derived);
        assert!(list.set_state("derived"));
        let props = list.effective_properties();
        assert_eq!(props.get("width").map(String::as_str), Some("200"));
        assert_eq!(props.get("color").map(String::as_str), Some("red"));
        assert!(!list.set_state("missing"));
    }

    #[test]
    fn state_lookup_and_remove_child() {
        let s = State::new("s1")
            .with_override(StateOverride::set_property("label", "Hi").with_target_name("btn"))
            .with_override(StateOverride::remove_child().with_target_name("panel"));
        assert_eq!(s.property_for(None, "label"), Some("Hi"));
        assert_eq!(s.style_for(None, "borderStyle"), None);
        assert!(s.removes_child("panel", None));
        assert!(!s.removes_child("other", None));
        assert!(s.derives_from("normal") == false);
    }

    #[test]
    fn transition_matching() {
        let exact = Transition::new("a", "b");
        let wild = Transition { to_state: "c".to_string(), ..Default::default() };
        let mut list = StateList::new();
        list.transitions.push(wild);
        list.transitions.push(exact);
        assert_eq!(list.transition_for("a", "b").unwrap().from_state, "a");
        assert_eq!(list.transition_for("x", "c").unwrap().to_state, "c");
        assert!(list.transition_for("x", "y").is_none());
    }

    #[test]
    fn apply_state_writes_node_fields_and_overrides() {
        use crate::core::UiRoot;
        let mut root = UiRoot::new(200.0, 100.0);
        let doc = root.mount(None, None);
        let btn = root.mount(None, Some(doc));
        root.tree.node_mut(btn).key = Some("btn".to_string());
        let panel = root.mount(None, Some(doc));
        root.tree.node_mut(panel).key = Some("panel".to_string());

        let mut list = StateList::new();
        let base = State::new("base")
            .with_override(StateOverride::set_property("width", "120").with_target_name("btn"))
            .with_override(StateOverride::set_style("color", "red").with_target_name("btn"));
        let detail = State::new("detail")
            .with_based_on("base")
            .with_override(StateOverride::set_property("text", "Hello").with_target_name("btn"))
            .with_override(StateOverride::remove_child().with_target_name("panel"));
        list.add_state(base);
        list.add_state(detail);
        let touched = apply_state(&mut root.tree, doc, &list, "detail");
        assert_eq!(touched, 4);
        assert_eq!(root.tree.node(btn).explicit.w, 120.0);
        assert_eq!(root.tree.node(btn).text, "Hello");
        assert_eq!(
            root.tree.node(btn).style_overrides.get("color"),
            Some(&StyleValue::Str("red".to_string()))
        );
        assert!(!root.tree.node(panel).visible);
        assert!(root.tree.node(btn).dirty.contains(DirtyFlags::MEASURE));
    }

    #[test]
    fn resolve_target_uses_explicit_id_then_key() {
        use crate::core::UiRoot;
        let mut root = UiRoot::new(100.0, 100.0);
        let doc = root.mount(None, None);
        let child = root.mount(None, Some(doc));
        root.tree.node_mut(child).key = Some("named".to_string());
        let o_name = StateOverride::set_property("text", "x").with_target_name("named");
        assert_eq!(resolve_target(&root.tree, doc, &o_name), Some(child));
        let o_id = StateOverride::set_property("text", "x").with_target(child);
        assert_eq!(resolve_target(&root.tree, doc, &o_id), Some(child));
        let o_none = StateOverride::set_property("text", "x");
        assert_eq!(resolve_target(&root.tree, doc, &o_none), Some(doc));
        let o_missing = StateOverride::set_property("text", "x").with_target_name("nope");
        assert_eq!(resolve_target(&root.tree, doc, &o_missing), None);
    }

    #[test]
    fn state_host_commits_and_records_transition() {
        use crate::core::UiRoot;
        let mut root = UiRoot::new(100.0, 100.0);
        let doc = root.mount(None, None);
        let mut host = StateHost::new();
        host = host
            .with_state(State::new("s1").with_override(StateOverride::set_property("text", "one")))
            .with_transition(Transition::new("default", "s1"));
        let mut events = Vec::new();
        assert!(!host.commit(&mut root.tree, doc, &mut events));
        assert!(host.set_state("s1"));
        assert!(host.commit(&mut root.tree, doc, &mut events));
        assert_eq!(root.tree.node(doc).text, "one");
        assert_eq!(host.changes, 1);
        assert_eq!(host.transition_count, 1);
        assert_eq!(host.last_transition.as_ref().unwrap().to_state, "s1");
        assert_eq!(host.current(), "s1");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, EventKind::PropertyChange);
        assert!(!host.commit(&mut root.tree, doc, &mut events));
    }
}
