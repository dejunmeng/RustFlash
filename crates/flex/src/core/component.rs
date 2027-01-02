//! 组件生命周期、构建/布局上下文与 UiRoot。

use super::events::{Event, EventKind, EventQueue};
use super::invalidate::DirtyFlags;
use super::measure::SimpleFontMetrics;
use super::node::{Node, NodeId};
use super::styles::StyleManager;
use super::tree::Tree;
use super::types::{EdgeMetrics, Px, Size};
use std::collections::{HashMap, HashSet};

pub struct BuildCtx<'a> {
    pub tree: &'a mut Tree,
    pub styles: &'a StyleManager,
    /// 组件在属性提交/事件处理中产生的待派发事件（`UiRoot` 收集后入队）。
    pub events: &'a mut Vec<Event>,
}

pub struct LayoutCtx<'a> {
    pub tree: &'a mut Tree,
    pub styles: &'a StyleManager,
    pub available: Size,
}

/// Flex 生命周期对应：createChildren / commitProperties / measure / updateDisplayList。
pub trait Component {
    fn class_name(&self) -> &'static str;
    fn create_children(&mut self, _id: NodeId, _ctx: &mut BuildCtx) {}
    fn commit_properties(&mut self, _id: NodeId, _ctx: &mut BuildCtx) {}
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
    }
    fn update_display_list(&mut self, _id: NodeId, _ctx: &mut LayoutCtx, _w: Px, _h: Px) {}
    fn on_event(&mut self, _id: NodeId, _ctx: &mut BuildCtx, _ev: &Event) {}
    /// `validate` 末尾的收尾钩子（在 commitProperties/measure/updateDisplayList
    /// 全部完成后调用），用于状态覆盖等必须最后生效的写入。
    fn post_validate(&mut self, _id: NodeId, _ctx: &mut BuildCtx) {}
    /// 每帧推进（`dt_ms` 毫秒）。返回 `true` 表示需要重绘/重排该节点。
    ///
    /// 由 `UiRoot::advance_time` 驱动，用于效果（`mx.effects`/`spark.effects`）、
    /// 定时器、媒体播放等与时间相关的组件。
    fn advance_time(&mut self, _id: NodeId, _ctx: &mut BuildCtx, _dt_ms: f64) -> bool {
        false
    }
    /// 将新声明中的属性应用到现有组件，并保留组件内部的运行时状态。
    ///
    /// 返回 `true` 表示已经原地更新；返回 `false` 表示调用方应替换组件。
    /// 大多数有状态的自定义组件可以覆盖此方法，从而在 keyed reconciliation
    /// 中继续保留组件实例。默认实现保守地选择替换，避免 silently 丢失属性。
    fn update_from(&mut self, _other: &dyn Component) -> bool {
        false
    }
    /// Reconcile a declaration into this component without losing runtime state.
    /// `Some(false)` means unchanged, `Some(true)` means updated in place, and
    /// `None` means the component must be replaced. The default preserves the
    /// legacy `update_from` behavior for existing components.
    fn update_from_with_status(&mut self, other: &dyn Component) -> Option<bool> {
        if self.update_from(other) {
            Some(true)
        } else {
            None
        }
    }
    /// 是否需要宿主（typed_ui）把指针按下/移动/抬起路由到本组件。
    ///
    /// 默认 `false`：指针交互走声明式 handler（`on_press` / `on_drag_at` 等）。
    /// 覆盖为 `true` 的组件（Button、Slider 等）会在按下时收到 `MouseDown`，
    /// 按住期间收到带本地坐标的 `MouseMove`，抬起时收到 `MouseUp` 与 `Click`。
    fn wants_pointer_events(&self) -> bool {
        false
    }
    /// 可选动作名：Click 事件处理完成后由 UiRoot 调用 `run_action`（如 MXML click=）。
    fn action(&self) -> Option<&str> {
        None
    }
    fn view_metrics(&self, _id: NodeId, _ctx: &LayoutCtx) -> EdgeMetrics {
        EdgeMetrics::default()
    }
    /// 最小运行时类型识别（供测试/宿主向下转型）。
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        None
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        None
    }
}

/// 样式类引用（ClassReference）与 MXML 标签到 Rust 构造器的注册表。
#[derive(Default)]
pub struct ClassRegistry {
    builders: HashMap<&'static str, fn() -> Box<dyn Component>>,
}

impl ClassRegistry {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn register(&mut self, name: &'static str, f: fn() -> Box<dyn Component>) {
        self.builders.insert(name, f);
    }
    pub fn create(&self, name: &str) -> Option<Box<dyn Component>> {
        self.builders.get(name).map(|f| f())
    }
    pub fn contains(&self, name: &str) -> bool {
        self.builders.contains_key(name)
    }
}

pub type Action = Box<dyn FnMut(&mut UiRoot)>;

pub struct UiRoot {
    pub tree: Tree,
    pub styles: StyleManager,
    pub classes: ClassRegistry,
    pub size: Size,
    pub queue: EventQueue,
    pub actions: HashMap<String, Action>,
    pub font_metrics: SimpleFontMetrics,
    components: HashMap<NodeId, Box<dyn Component>>,
    validate_batch: Vec<NodeId>,
}

impl UiRoot {
    pub fn new(width: Px, height: Px) -> Self {
        Self {
            tree: Tree::new(),
            styles: StyleManager::new(),
            classes: ClassRegistry::new(),
            size: Size::new(width, height),
            queue: EventQueue::new(),
            actions: HashMap::new(),
            font_metrics: SimpleFontMetrics,
            components: HashMap::new(),
            validate_batch: Vec::new(),
        }
    }

    /// 挂载一个组件节点；若 `comp` 为 None 则仅建裸节点（布局占位）。
    pub fn mount(&mut self, comp: Option<Box<dyn Component>>, parent: Option<NodeId>) -> NodeId {
        let class_name = comp
            .as_ref()
            .map(|c| c.class_name())
            .unwrap_or("mx.core.UIComponent");
        let id = self.tree.add_node(class_name);
        if let Some(c) = comp {
            self.components.insert(id, c);
        }
        if let Some(pid) = parent {
            self.tree.add_child(pid, id);
        }
        // 挂载后立即 createChildren（与 Flex 一致）
        if self.components.contains_key(&id) {
            let mut events = Vec::new();
            let mut ctx = BuildCtx { tree: &mut self.tree, styles: &self.styles, events: &mut events };
            if let Some(c) = self.components.get_mut(&id) {
                c.create_children(id, &mut ctx);
            }
        }
        id
    }

    /// 取出组件但保留节点，供 reconciliation 原地更新属性。
    pub fn take_component(&mut self, id: NodeId) -> Option<Box<dyn Component>> {
        self.components.remove(&id)
    }

    /// putComponent 不触发 createChildren，用于保留旧组件的内部子节点。
    pub fn put_component(&mut self, id: NodeId, comp: Box<dyn Component>) {
        self.tree.node_mut(id).class_name = comp.class_name();
        self.components.insert(id, comp);
    }

    /// 删除子树及其中所有组件，并返回被删除的 NodeId。
    pub fn remove_subtree(&mut self, id: NodeId) -> Vec<NodeId> {
        let ids = self.tree.subtree_ids(id);
        for current in &ids {
            self.components.remove(current);
        }
        self.tree.remove_subtree(id);
        ids
    }

    /// Run the component's child/property initialization on the retained
    /// node without resetting its geometry, style, or display-list state.
    pub(crate) fn refresh_component_children(&mut self, id: NodeId) {
        if !self.tree.is_alive(id) {
            return;
        }
        let mut events = Vec::new();
        let mut ctx = BuildCtx {
            tree: &mut self.tree,
            styles: &self.styles,
            events: &mut events,
        };
        if let Some(component) = self.components.get_mut(&id) {
            component.create_children(id, &mut ctx);
        }
    }

    /// Rebuild a node's component-owned fields and internal children in
    /// place while retaining its NodeId, key, parent, typed children, and
    /// Component instance. Used by declarative reconciliation to avoid
    /// allocating a complete temporary component tree on every view pass.
    pub fn reinit_node(&mut self, id: NodeId) {
        if !self.tree.is_alive(id) {
            return;
        }
        let (parent, key, typed_element, alive, old_children, old_raw) = {
            let n = self.tree.node(id);
            (
                n.parent,
                n.key.clone(),
                n.typed_element,
                n.alive,
                n.children.clone(),
                n.raw_children.clone(),
            )
        };
        let typed_children: Vec<NodeId> = old_children
            .iter()
            .copied()
            .filter(|c| self.tree.is_alive(*c) && self.tree.node(*c).typed_element)
            .collect();
        let typed_raw: Vec<NodeId> = old_raw
            .iter()
            .copied()
            .filter(|c| self.tree.is_alive(*c) && self.tree.node(*c).typed_element)
            .collect();
        let typed_set: HashSet<NodeId> = typed_children
            .iter()
            .chain(typed_raw.iter())
            .copied()
            .collect();
        let internal: Vec<NodeId> = old_children
            .iter()
            .chain(old_raw.iter())
            .copied()
            .filter(|c| !typed_set.contains(c) && self.tree.is_alive(*c))
            .collect();
        for child in internal {
            if self.tree.is_alive(child) {
                self.remove_subtree(child);
            }
        }
        let class_name = self
            .components
            .get(&id)
            .map(|c| c.class_name())
            .unwrap_or_else(|| self.tree.node(id).class_name);
        let mut fresh = Node::new(class_name);
        fresh.parent = parent;
        fresh.key = key;
        fresh.typed_element = typed_element;
        fresh.alive = alive;
        *self.tree.node_mut(id) = fresh;
        if self.components.contains_key(&id) {
            let mut events = Vec::new();
            let mut ctx = BuildCtx { tree: &mut self.tree, styles: &self.styles, events: &mut events };
            if let Some(c) = self.components.get_mut(&id) {
                c.create_children(id, &mut ctx);
            }
        }
        for child in typed_children {
            if self.tree.is_alive(child) {
                self.tree.node_mut(child).parent = Some(id);
                self.tree.node_mut(id).children.push(child);
            }
        }
        for child in typed_raw {
            if self.tree.is_alive(child) {
                self.tree.node_mut(child).parent = Some(id);
                self.tree.node_mut(id).raw_children.push(child);
            }
        }
    }

    /// Replace the component stored at a retained node and rebuild its
    /// internal children, preserving typed children and the node identity.
    pub fn replace_component_in_place(&mut self, id: NodeId, comp: Box<dyn Component>) {
        self.components.insert(id, comp);
        self.reinit_node(id);
    }

    pub fn add_action(&mut self, name: impl Into<String>, f: impl FnMut(&mut UiRoot) + 'static) {
        self.actions.insert(name.into(), Box::new(f));
    }

    pub fn run_action(&mut self, name: &str) {
        if let Some(mut a) = self.actions.remove(name) {
            a(self);
            self.actions.insert(name.to_string(), a);
        }
    }

    pub fn dispatch(&mut self, ev: Event) {
        self.queue.push(ev);
    }

    /// 处理事件队列：向直接目标派发 on_event。
    pub fn flush_events(&mut self) {
        let events = self.queue.drain();
        for ev in events {
            let target = match ev.target {
                Some(t) => t,
                None => continue,
            };
            let mut action_name: Option<String> = None;
            let mut produced: Vec<Event> = Vec::new();
            if let Some(mut c) = self.components.remove(&target) {
                let mut ctx = BuildCtx { tree: &mut self.tree, styles: &self.styles, events: &mut produced };
                c.on_event(target, &mut ctx, &ev);
                if ev.kind == EventKind::Click {
                    action_name = c.action().map(|a| a.to_string());
                }
                self.components.insert(target, c);
            }
            for e in produced {
                self.queue.push(e);
            }
            if let Some(name) = action_name {
                self.run_action(&name);
            }
        }
    }

    /// 推进一帧（`dt_ms` 毫秒）：驱动所有组件的 `advance_time`，收集产生的
    /// 事件入队，并把发生变化的节点标脏。
    pub fn advance_time(&mut self, dt_ms: f64) {
        let ids: Vec<NodeId> = self.components.keys().copied().collect();
        let mut events: Vec<Event> = Vec::new();
        let mut changed: Vec<NodeId> = Vec::new();
        for id in ids {
            if !self.tree.is_alive(id) {
                continue;
            }
            if let Some(mut c) = self.components.remove(&id) {
                let mut ctx = BuildCtx {
                    tree: &mut self.tree,
                    styles: &self.styles,
                    events: &mut events,
                };
                let ch = c.advance_time(id, &mut ctx, dt_ms);
                self.components.insert(id, c);
                if ch {
                    changed.push(id);
                }
            }
        }
        for id in changed {
            if self.tree.is_alive(id) {
                self.tree.node_mut(id).dirty.insert(DirtyFlags::DISPLAY_LIST);
            }
        }
        for ev in events {
            self.queue.push(ev);
        }
    }

    pub fn validate_now(&mut self) {
        self.validate();
    }

    /// 顺序：PROPERTIES -> MEASURE -> SIZE(解析实际尺寸) -> DISPLAY_LIST。
    ///
    /// 与传统的整树四遍扫描不同，这里只处理自上次 validate 以来通过
    /// `Tree::node_mut` / `Tree::add_node` 进入脏队列的节点。队列为空时
    /// 直接返回（O(1)）；无 diff 更新路径只触碰 1 个绑定节点时，validate
    /// 也只处理该节点及其被标记的祖先。
    pub fn validate(&mut self) {
        let mut batch = std::mem::take(&mut self.validate_batch);
        self.tree.drain_dirty_queue(&mut batch);
        if batch.is_empty() {
            self.validate_batch = batch;
            return;
        }
        batch.sort_unstable();
        batch.dedup();
        // 1. commitProperties
        for id in &batch {
            if !self.tree.is_alive(*id)
                || !self.tree.node(*id).dirty.contains(DirtyFlags::PROPERTIES)
            {
                continue;
            }
            if let Some(mut c) = self.components.remove(id) {
                let mut produced: Vec<Event> = Vec::new();
                let mut ctx = BuildCtx { tree: &mut self.tree, styles: &self.styles, events: &mut produced };
                c.commit_properties(*id, &mut ctx);
                self.components.insert(*id, c);
                for e in produced {
                    self.queue.push(e);
                }
            }
            if self.tree.is_alive(*id) {
                self.tree
                    .node_mut_no_queue(*id)
                    .dirty
                    .remove(DirtyFlags::PROPERTIES);
            }
        }
        // 2. measure（逆序：先叶子后父容器，父容器测量时子节点 measured 已就绪）
        for id in batch.iter().rev() {
            if !self.tree.is_alive(*id)
                || !self.tree.node(*id).dirty.contains(DirtyFlags::MEASURE)
            {
                continue;
            }
            let parent_avail = self.tree.node(*id).parent.map(|p| self.tree.node(p).actual);
            let avail = parent_avail.unwrap_or(self.size);
            if let Some(mut c) = self.components.remove(id) {
                let mut ctx = LayoutCtx {
                    tree: &mut self.tree,
                    styles: &self.styles,
                    available: avail,
                };
                let m = c.measure(*id, &mut ctx);
                self.components.insert(*id, c);
                self.tree.node_mut_no_queue(*id).measured = m;
            }
            if self.tree.is_alive(*id) {
                let n = self.tree.node_mut_no_queue(*id);
                n.dirty.remove(DirtyFlags::MEASURE);
                n.dirty.insert(DirtyFlags::SIZE);
            }
        }
        // 3. resolve actual sizes
        for id in &batch {
            if !self.tree.is_alive(*id)
                || !self.tree.node(*id).dirty.contains(DirtyFlags::SIZE)
            {
                continue;
            }
            let parent = self.tree.node(*id).parent;
            let parent_avail = if parent.is_none() {
                Some(self.size)
            } else {
                parent.map(|p| self.tree.node(p).actual)
            };
            self.tree.resolve_actual(*id, parent_avail);
            let n = self.tree.node_mut_no_queue(*id);
            n.dirty.remove(DirtyFlags::SIZE);
            n.dirty.insert(DirtyFlags::DISPLAY_LIST);
        }
        // 4. updateDisplayList
        for id in &batch {
            if !self.tree.is_alive(*id)
                || !self.tree.node(*id).dirty.contains(DirtyFlags::DISPLAY_LIST)
            {
                continue;
            }
            let (w, h) = {
                let n = self.tree.node(*id);
                (n.actual.w, n.actual.h)
            };
            let avail = Size::new(w, h);
            if let Some(mut c) = self.components.remove(id) {
                let mut ctx = LayoutCtx {
                    tree: &mut self.tree,
                    styles: &self.styles,
                    available: avail,
                };
                c.update_display_list(*id, &mut ctx, w, h);
                self.components.insert(*id, c);
            }
            if self.tree.is_alive(*id) {
                self.tree
                    .node_mut_no_queue(*id)
                    .dirty
                    .remove(DirtyFlags::DISPLAY_LIST);
            }
        }
        // 5. postValidate（子节点之后、父节点最后；用于状态覆盖等最终写入）
        let mut produced: Vec<Event> = Vec::new();
        for id in batch.iter().rev() {
            if !self.tree.is_alive(*id) {
                continue;
            }
            if let Some(mut c) = self.components.remove(id) {
                let mut ctx = BuildCtx { tree: &mut self.tree, styles: &self.styles, events: &mut produced };
                c.post_validate(*id, &mut ctx);
                self.components.insert(*id, c);
            }
        }
        for e in produced {
            self.queue.push(e);
        }
        self.validate_batch = batch;
    }

    pub fn component(&self, id: NodeId) -> Option<&dyn Component> {
        self.components.get(&id).map(|c| c.as_ref())
    }
    pub fn component_mut(&mut self, id: NodeId) -> Option<&mut (dyn Component + 'static)> {
        self.components.get_mut(&id).map(|c| c.as_mut())
    }

    pub fn pointer_up(&mut self, px: Px, py: Px) -> Option<NodeId> {
        self.pointer_up_with_modifiers(px, py, false, false)
    }

    pub fn pointer_up_with_modifiers(
        &mut self,
        px: Px,
        py: Px,
        shift: bool,
        ctrl: bool,
    ) -> Option<NodeId> {
        let hit = self.tree.hit_test(0, px, py)?;
        let rect = self.tree.local_rect(hit);
        self.dispatch(Event::with_pointer_modifiers(
            EventKind::Click,
            hit,
            px - rect.x,
            py - rect.y,
            shift,
            ctrl,
        ));
        self.flush_events();
        Some(hit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::types::Rect;

    struct TestButton {
        clicks: usize,
    }

    impl Component for TestButton {
        fn class_name(&self) -> &'static str {
            "mx.controls.Button"
        }
        fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
            let lbl = ctx.tree.add_node("mx.controls.Label");
            ctx.tree.node_mut(lbl).measured = Size::new(40.0, 16.0);
            ctx.tree.add_child(id, lbl);
            ctx.tree.node_mut(id).button_mode = true;
        }
        fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
            let mut s = Size::default();
            if let Some(child) = ctx.tree.get_child_at(id, 0) {
                s = ctx.tree.node(child).measured;
            }
            s
        }
        fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
            if let Some(child) = ctx.tree.get_child_at(id, 0) {
                ctx.tree.node_mut(child).pos = (4.0, 2.0);
                ctx.tree.node_mut(child).actual = Size::new(w - 8.0, h - 4.0);
            }
        }
        fn on_event(&mut self, _id: NodeId, _ctx: &mut BuildCtx, ev: &Event) {
            if ev.kind == EventKind::Click {
                self.clicks += 1;
            }
        }
    }

    struct Tick;
    impl Component for Tick {
        fn class_name(&self) -> &'static str {
            "test.Tick"
        }
    }

    #[test]
    fn lifecycle_and_click() {
        let mut root = UiRoot::new(300.0, 200.0);
        let b = root.mount(Some(Box::new(TestButton { clicks: 0 })), None);
        root.tree.node_mut(b).explicit = Size::new(100.0, 30.0);
        root.tree.node_mut(b).pos = (10.0, 10.0);
        root.validate();
        let n = root.tree.node(b);
        assert_eq!(n.actual, Size::new(100.0, 30.0));
        let child = n.children[0];
        assert_eq!(root.tree.node(child).pos, (4.0, 2.0));
        assert_eq!(root.tree.node(child).actual, Size::new(92.0, 26.0));
        assert_eq!(root.tree.local_rect(b), Rect::new(10.0, 10.0, 100.0, 30.0));

        // 命中在子节点 Label 上（当前 flush_events 只向直接目标派发）
        let hit = root.pointer_up(20.0, 20.0).unwrap();
        assert_eq!(hit, child);

        // 直接向按钮派发 Click 验证 on_event
        root.dispatch(Event::with_target(EventKind::Click, b));
        root.flush_events();
        let compiled: &dyn Component = root.component(b).unwrap();
        assert_eq!(compiled.class_name(), "mx.controls.Button");
        // 通过动作闭包验证按钮点击后的副作用可观察
        root.add_action("bump", |r| r.tree.node_mut(0).visible = false);
        root.run_action("bump");
        assert!(!root.tree.node(0).visible);
    }

    struct CountingComponent {
        commits: std::rc::Rc<std::cell::Cell<usize>>,
        measures: std::rc::Rc<std::cell::Cell<usize>>,
        updates: std::rc::Rc<std::cell::Cell<usize>>,
    }

    impl Component for CountingComponent {
        fn class_name(&self) -> &'static str {
            "test.Counting"
        }
        fn commit_properties(&mut self, _id: NodeId, _ctx: &mut BuildCtx) {
            self.commits.set(self.commits.get() + 1);
        }
        fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
            self.measures.set(self.measures.get() + 1);
            Size::new(20.0, 10.0)
        }
        fn update_display_list(&mut self, _id: NodeId, _ctx: &mut LayoutCtx, _w: Px, _h: Px) {
            self.updates.set(self.updates.get() + 1);
        }
    }

    #[test]
    fn validate_only_processes_dirty_queue_nodes() {
        let mut root = UiRoot::new(200.0, 100.0);
        let root_id = root.mount(Some(Box::new(Tick)), None);
        let (a_commit, a_measure, a_update) = (
            std::rc::Rc::new(std::cell::Cell::new(0)),
            std::rc::Rc::new(std::cell::Cell::new(0)),
            std::rc::Rc::new(std::cell::Cell::new(0)),
        );
        let (b_commit, b_measure, b_update) = (
            std::rc::Rc::new(std::cell::Cell::new(0)),
            std::rc::Rc::new(std::cell::Cell::new(0)),
            std::rc::Rc::new(std::cell::Cell::new(0)),
        );
        let a = root.mount(
            Some(Box::new(CountingComponent {
                commits: a_commit.clone(),
                measures: a_measure.clone(),
                updates: a_update.clone(),
            })),
            Some(root_id),
        );
        let _b = root.mount(
            Some(Box::new(CountingComponent {
                commits: b_commit.clone(),
                measures: b_measure.clone(),
                updates: b_update.clone(),
            })),
            Some(root_id),
        );
        root.validate();
        assert_eq!(a_measure.get(), 1);
        assert_eq!(b_measure.get(), 1);

        // Reset counters. An empty dirty queue must not invoke any callbacks.
        for c in [&a_commit, &a_measure, &a_update, &b_commit, &b_measure, &b_update] {
            c.set(0);
        }
        root.validate();
        assert_eq!((a_commit.get(), a_measure.get(), a_update.get()), (0, 0, 0));
        assert_eq!((b_commit.get(), b_measure.get(), b_update.get()), (0, 0, 0));

        // Only `a` is marked dirty; `b` must not be visited by validate().
        root.tree.node_mut(a).dirty.insert(DirtyFlags::ALL);
        root.validate();
        assert_eq!((a_commit.get(), a_measure.get(), a_update.get()), (1, 1, 1));
        assert_eq!((b_commit.get(), b_measure.get(), b_update.get()), (0, 0, 0));
    }

    #[test]
    fn actions_and_registry() {
        let mut root = UiRoot::new(100.0, 100.0);
        root.add_action("doClick", |r| {
            r.size = Size::new(50.0, 50.0);
        });
        root.run_action("doClick");
        assert_eq!(root.size, Size::new(50.0, 50.0));

        let mut reg = ClassRegistry::new();
        reg.register("mx.controls.Button", || Box::new(Tick));
        assert!(reg.contains("mx.controls.Button"));
        let c = reg.create("mx.controls.Button").unwrap();
        assert_eq!(c.class_name(), "test.Tick");
        assert!(reg.create("nope").is_none());
    }
}
