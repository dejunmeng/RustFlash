//! mx.modules.*：模块加载（`ModuleLoader` / `Module`）。
//!
//! 对齐 Flex SDK `mx.modules.ModuleLoader` 的核心属性与生命周期：
//! - `url`、`loadForCompatibility`（默认 false）、`trustContent`（默认 false）、
//!   `applicationDomain`（字符串占位）、`child`（加载完成后的子节点）。
//! - `load(url=None)`：开始加载（状态 → Loading，`percentLoaded = 0`）；
//!   `unloadAndStop()`：卸载并清零。
//! - `complete_load(child_class)`：模拟加载完成，创建子组件节点。
//! - 状态：`ModuleState::{Unloaded, Loading, Loaded, Error}`。
//! - 测量尺寸取子组件尺寸（无子组件时为 0×0）。

use crate::core::{
    BuildCtx, Component, DirtyFlags, Event, EventKind, LayoutCtx, NodeId, Px, Size,
};

/// 模块加载状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleState {
    Unloaded,
    Loading,
    Loaded,
    Error,
}

#[derive(Clone, Debug)]
pub struct ModuleLoader {
    pub url: String,
    pub load_for_compatibility: bool,
    pub trust_content: bool,
    pub application_domain: Option<String>,
    pub state: ModuleState,
    /// 已加载的模块 URL（卸载后保留到下次加载）。
    pub loaded_url: String,
    /// 加载完成时创建的子组件类名（`None` 表示不自动创建子组件）。
    pub child_class: Option<&'static str>,
    pub child: Option<NodeId>,
    pub bytes_loaded: f64,
    pub bytes_total: f64,
    pub error: Option<String>,
    pub load_count: usize,
    pub unload_count: usize,
    pub complete_events: usize,
    pub progress_events: usize,
}

impl Default for ModuleLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl ModuleLoader {
    pub fn new() -> Self {
        Self {
            url: String::new(),
            load_for_compatibility: false,
            trust_content: false,
            application_domain: None,
            state: ModuleState::Unloaded,
            loaded_url: String::new(),
            child_class: None,
            child: None,
            bytes_loaded: 0.0,
            bytes_total: 0.0,
            error: None,
            load_count: 0,
            unload_count: 0,
            complete_events: 0,
            progress_events: 0,
        }
    }
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = url.into();
        self
    }
    pub fn with_child_class(mut self, class: &'static str) -> Self {
        self.child_class = Some(class);
        self
    }

    /// `load(url=None)`：开始加载。
    pub fn load(&mut self, url: Option<&str>) {
        if let Some(u) = url {
            self.url = u.to_string();
        }
        if self.url.is_empty() {
            self.state = ModuleState::Error;
            self.error = Some("URL is empty".to_string());
            return;
        }
        self.state = ModuleState::Loading;
        self.error = None;
        self.bytes_loaded = 0.0;
        self.bytes_total = 0.0;
        self.load_count += 1;
    }

    /// `unloadAndStop(GC=true)`：卸载模块并清理子组件。
    pub fn unload_and_stop(&mut self, tree: Option<&mut crate::core::Tree>) {
        if let Some(t) = tree {
            if let Some(c) = self.child.take() {
                if t.is_alive(c) {
                    t.remove_subtree(c);
                }
            }
        } else {
            self.child = None;
        }
        self.state = ModuleState::Unloaded;
        self.loaded_url.clear();
        self.bytes_loaded = 0.0;
        self.bytes_total = 0.0;
        self.unload_count += 1;
    }

    /// 推进加载进度（字节）。
    pub fn advance_loading(&mut self, bytes_loaded: f64, bytes_total: f64) {
        if self.state != ModuleState::Loading {
            return;
        }
        self.bytes_loaded = bytes_loaded.max(0.0);
        self.bytes_total = bytes_total.max(0.0);
        self.progress_events += 1;
    }

    /// `percentLoaded`：0..=100。
    pub fn percent_loaded(&self) -> f64 {
        if self.bytes_total <= 0.0 {
            return 0.0;
        }
        ((self.bytes_loaded / self.bytes_total) * 100.0).clamp(0.0, 100.0)
    }

    /// 加载失败。
    pub fn fail(&mut self, message: impl Into<String>) {
        self.state = ModuleState::Error;
        self.error = Some(message.into());
    }

    /// 模拟加载完成：创建子组件节点（若指定了 `child_class`）。
    pub fn complete_load(&mut self, tree: &mut crate::core::Tree, id: NodeId) {
        if self.state != ModuleState::Loading {
            return;
        }
        self.state = ModuleState::Loaded;
        self.loaded_url = self.url.clone();
        if self.bytes_total <= 0.0 {
            self.bytes_loaded = 1.0;
            self.bytes_total = 1.0;
        } else {
            self.bytes_loaded = self.bytes_total;
        }
        self.complete_events += 1;
        if let Some(class) = self.child_class {
            if let Some(old) = self.child.take() {
                if tree.is_alive(old) {
                    tree.remove_subtree(old);
                }
            }
            let c = tree.add_node(class);
            tree.add_child(id, c);
            self.child = Some(c);
        }
        tree.node_mut(id).dirty.insert(DirtyFlags::MEASURE);
    }

    /// `isReady` / 是否已加载完成。
    pub fn is_ready(&self) -> bool {
        self.state == ModuleState::Loaded
    }
}

/// `mx.modules.Module`：模块根对象（非可视）。
#[derive(Clone, Debug)]
pub struct Module {
    pub url: String,
    pub loaded: bool,
    pub unloaded: bool,
    pub factory: Option<&'static str>,
}

impl Default for Module {
    fn default() -> Self {
        Self::new()
    }
}

impl Module {
    pub fn new() -> Self {
        Self {
            url: String::new(),
            loaded: false,
            unloaded: false,
            factory: None,
        }
    }
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = url.into();
        self
    }
    pub fn create(&mut self) {
        self.loaded = true;
        self.unloaded = false;
    }
    pub fn unload(&mut self) {
        self.loaded = false;
        self.unloaded = true;
    }
}

impl Component for Module {
    fn class_name(&self) -> &'static str {
        "mx.modules.Module"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.explicit = Size::new(0.0, 0.0);
        n.include_in_layout = false;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

impl Component for ModuleLoader {
    fn class_name(&self) -> &'static str {
        "mx.modules.ModuleLoader"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.explicit = Size::new(0.0, 0.0);
        n.include_in_layout = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        // 若 url 已设置且尚未加载，自动开始加载（对齐 autoLoad 行为）。
        if self.state == ModuleState::Unloaded && !self.url.is_empty() && self.load_count == 0 {
            self.load(None);
        }
        let state = match self.state {
            ModuleState::Unloaded => "unloaded",
            ModuleState::Loading => "loading",
            ModuleState::Loaded => "loaded",
            ModuleState::Error => "error",
        };
        let n = ctx.tree.node_mut(id);
        n.style_overrides.insert(
            "moduleState".to_string(),
            crate::core::StyleValue::Str(state.to_string()),
        );
        if let Some(c) = self.child {
            if ctx.tree.is_alive(c) {
                let pct = self.percent_loaded() as f32;
                ctx.tree.node_mut(c).style_overrides.insert(
                    "modulePercentLoaded".to_string(),
                    crate::core::StyleValue::Number(pct),
                );
            }
        }
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        if let Some(c) = self.child {
            if ctx.tree.is_alive(c) {
                let n = ctx.tree.node(c);
                return Size::new(
                    n.actual.w.max(n.measured.w),
                    n.actual.h.max(n.measured.h),
                );
            }
        }
        let _ = id;
        Size::default()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        if let Some(c) = self.child {
            if ctx.tree.is_alive(c) {
                let n = ctx.tree.node_mut(c);
                n.pos = (0.0, 0.0);
                if w > 0.0 || h > 0.0 {
                    n.actual = Size::new(w, h);
                }
            }
        }
    }
    fn on_event(&mut self, _id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Show && self.state == ModuleState::Unloaded && !self.url.is_empty() {
            self.load(None);
        }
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
    use crate::core::UiRoot;

    #[test]
    fn module_loader_lifecycle_and_child_creation() {
        let mut root = UiRoot::new(200.0, 100.0);
        let id = root.mount(
            Some(Box::new(
                ModuleLoader::new()
                    .with_url("modules/Chart.swf")
                    .with_child_class("mx.controls.Label"),
            )),
            None,
        );
        root.validate();
        // 自动开始加载。
        let loader = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<ModuleLoader>())
            .unwrap();
        assert_eq!(loader.state, ModuleState::Loading);
        assert_eq!(loader.load_count, 1);

        // 推进进度。
        let mut boxed = root.take_component(id).unwrap();
        {
            let l = boxed.as_any_mut().unwrap().downcast_mut::<ModuleLoader>().unwrap();
            l.advance_loading(50.0, 100.0);
            assert_eq!(l.percent_loaded(), 50.0);
            l.complete_load(&mut root.tree, id);
            assert!(l.is_ready());
            assert_eq!(l.percent_loaded(), 100.0);
            assert_eq!(l.complete_events, 1);
            assert_eq!(l.loaded_url, "modules/Chart.swf");
            assert!(l.child.is_some());
        }
        root.put_component(id, boxed);
        let child = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<ModuleLoader>())
            .unwrap()
            .child
            .unwrap();
        assert_eq!(root.tree.node(child).class_name, "mx.controls.Label");
        assert_eq!(root.tree.node(id).children, vec![child]);

        // 卸载。
        let mut boxed = root.take_component(id).unwrap();
        {
            let l = boxed.as_any_mut().unwrap().downcast_mut::<ModuleLoader>().unwrap();
            l.unload_and_stop(Some(&mut root.tree));
            assert_eq!(l.state, ModuleState::Unloaded);
            assert!(l.child.is_none());
            assert_eq!(l.unload_count, 1);
        }
        root.put_component(id, boxed);
        assert!(!root.tree.is_alive(child));
    }

    #[test]
    fn module_loader_empty_url_reports_error() {
        let mut root = UiRoot::new(100.0, 100.0);
        let id = root.mount(Some(Box::new(ModuleLoader::new())), None);
        root.validate();
        let comp = root.component_mut(id).unwrap().as_any_mut().unwrap();
        let l = comp.downcast_mut::<ModuleLoader>().unwrap();
        l.load(None);
        assert_eq!(l.state, ModuleState::Error);
        assert!(l.error.is_some());
        assert!(!l.is_ready());
        l.fail("404");
        assert!(l.error.as_deref() == Some("404"));
    }

    #[test]
    fn module_factory_and_unload() {
        let mut m = Module::new().with_url("a.swf");
        assert!(!m.loaded);
        m.create();
        assert!(m.loaded);
        m.unload();
        assert!(m.unloaded);
        assert_eq!(m.url, "a.swf");
    }
}
