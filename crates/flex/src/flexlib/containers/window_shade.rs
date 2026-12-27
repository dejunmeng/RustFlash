//! flexlib.containers.WindowShade：标题栏 + 可折叠内容区。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, ScrollPolicy, SimpleFontMetrics,
    Size, StyleValue, TextMeasurer,
};

pub const DEFAULT_HEADER_HEIGHT: Px = 22.0;

pub struct WindowShade {
    pub label: String,
    pub opened: bool,
    pub header_height: Px,
    pub header_at_top: bool,
    pub clicks_on_header: usize,
    pub last_style_change: Option<String>,
}

impl WindowShade {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            opened: true,
            header_height: DEFAULT_HEADER_HEIGHT,
            header_at_top: true,
            clicks_on_header: 0,
            last_style_change: None,
        }
    }
    pub fn toggle(&mut self) {
        self.opened = !self.opened;
    }
    pub fn style_changed(&mut self, style_prop: &str) {
        self.last_style_change = Some(style_prop.to_string());
    }
}

impl Default for WindowShade {
    fn default() -> Self {
        Self::new("")
    }
}

impl Component for WindowShade {
    fn class_name(&self) -> &'static str {
        "flexlib.containers.WindowShade"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.v_scroll = ScrollPolicy::Off;
        n.h_scroll = ScrollPolicy::Off;
        // 头部区域可点击（折叠开关）
        n.button_mode = true;
        n.mouse_children = true;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.label.clone();
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let children = ctx.tree.node(id).children.clone();
        // 上一次 validate 折叠时隐藏了内容子节点；重新展开的 measure 阶段仍需把它们计入高度。
        let was_collapsed = ctx
            .tree
            .node(id)
            .style_overrides
            .get("collapsed")
            .and_then(|v| v.as_bool())
            == Some(true);
        let header_w = SimpleFontMetrics.measure(&self.label, 12.0).w + 16.0;
        let mut max_w = header_w;
        let mut sum_h = 0.0f32;
        for c in children {
            let n = ctx.tree.node(c);
            if !n.include_in_layout || (!n.visible && !was_collapsed) {
                continue;
            }
            let sz = if n.actual.w > 0.0 && n.actual.h > 0.0 {
                n.actual
            } else {
                n.explicit_or_measured()
            };
            max_w = max_w.max(sz.w);
            sum_h += sz.h;
        }
        let h = if self.opened { self.header_height + sum_h } else { self.header_height };
        Size::new(max_w, h)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: f32, _h: f32) {
        // 折叠状态写入 styleOverrides，供皮肤层与命中测试读取。
        let was_open = {
            let n = ctx.tree.node_mut(id);
            let was = n.style_overrides.get("collapsed").and_then(|v| v.as_bool()) != Some(true);
            n.style_overrides.insert("collapsed".into(), StyleValue::Bool(!self.opened));
            was
        };
        let _ = was_open;
        let children = ctx.tree.node(id).children.clone();
        let mut y = if self.header_at_top {
            self.header_height
        } else {
            0.0
        };
        for c in children {
            let (include, actual, pw) = {
                let n = ctx.tree.node(c);
                (n.include_in_layout, n.actual, n.percent.w)
            };
            if !include {
                continue;
            }
            let n = ctx.tree.node_mut(c);
            n.visible = self.opened;
            if pw.is_finite() {
                n.actual.w = w * pw / 100.0;
            }
            let ch = actual.h;
            if self.opened {
                n.pos = (0.0, y);
                y += ch;
            } else {
                // 折叠：内容区收起并隐藏
                n.pos = (0.0, self.header_height);
            }
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks_on_header += 1;
            self.toggle();
            let n = ctx.tree.node_mut(id);
            n.dirty.insert(crate::core::DirtyFlags::ALL);
            // 折叠状态以背景色标记可观察（打开=白，折叠=灰），便于测试/渲染阶段
            n.background_color = Some(if self.opened {
                crate::core::Color::WHITE
            } else {
                crate::core::Color::from_rgb(0xEF, 0xEF, 0xEF)
            });
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
