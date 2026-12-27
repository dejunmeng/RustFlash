//! mx.core.UIComponent：最小基类与样式/内边距辅助函数。

use crate::core::{
    BoxDirection, Component, EdgeMetrics, LayoutCtx, NodeId, StyleManager, StyleValue, Tree,
};

/// 无内部子节点的最小 UIComponent（可作占位/基类）。
#[derive(Default)]
pub struct UIComponent {
    pub direction: BoxDirection,
}

impl Default for BoxDirection {
    fn default() -> Self {
        BoxDirection::Horizontal
    }
}

impl UIComponent {
    pub fn new() -> Self {
        Self { direction: BoxDirection::Horizontal }
    }
}

impl Component for UIComponent {
    fn class_name(&self) -> &'static str {
        "mx.core.UIComponent"
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// 读取样式（内联覆盖 > styleName 类声明 > 内置默认 > 类型选择器），支持数字/颜色/字符串/布尔。
pub fn style_f32(tree: &Tree, id: NodeId, styles: &StyleManager, key: &str, default: f32) -> f32 {
    let n = tree.node(id);
    match styles.get_style(n.class_name, n.style_name.as_deref(), key, &n.style_overrides) {
        Some(StyleValue::Number(v)) => *v,
        Some(StyleValue::Numbers(v)) => v.first().copied().unwrap_or(default),
        Some(StyleValue::Str(s)) => s.parse::<f32>().unwrap_or(default),
        _ => default,
    }
}

pub fn style_bool(tree: &Tree, id: NodeId, styles: &StyleManager, key: &str, default: bool) -> bool {
    let n = tree.node(id);
    match styles.get_style(n.class_name, n.style_name.as_deref(), key, &n.style_overrides) {
        Some(v) => v.as_bool().unwrap_or(default),
        None => default,
    }
}

/// padding 四边（默认 0），对应 `getStyle("paddingLeft")` 等。
pub fn padding(tree: &Tree, id: NodeId, styles: &StyleManager) -> EdgeMetrics {
    EdgeMetrics::new(
        style_f32(tree, id, styles, "paddingLeft", 0.0),
        style_f32(tree, id, styles, "paddingTop", 0.0),
        style_f32(tree, id, styles, "paddingRight", 0.0),
        style_f32(tree, id, styles, "paddingBottom", 0.0),
    )
}

/// 供容器在布局前预读当前节点的 padding（避免借用冲突）。
pub fn padding_of(node: &crate::core::Node) -> EdgeMetrics {
    let get = |k: &str| -> f32 {
        match node.style_overrides.get(k) {
            Some(StyleValue::Number(v)) => *v,
            _ => 0.0,
        }
    };
    EdgeMetrics::new(get("paddingLeft"), get("paddingTop"), get("paddingRight"), get("paddingBottom"))
}

pub fn available_inner(node: &crate::core::Node, w: f32, h: f32) -> (f32, f32, EdgeMetrics) {
    let vm = padding_of(node);
    ((w - vm.horizontal()).max(0.0), (h - vm.vertical()).max(0.0), vm)
}

/// 容器内容区（供 Canvas/Panel 等读取）。
pub fn frame_of(tree: &Tree, id: NodeId, styles: &StyleManager) -> EdgeMetrics {
    padding(tree, id, styles)
}

/// 校验 LayoutCtx 可用（保留给需要 styles 的组件调用）。
pub fn ctx_padding(ctx: &LayoutCtx, id: NodeId) -> EdgeMetrics {
    padding(ctx.tree, id, ctx.styles)
}
