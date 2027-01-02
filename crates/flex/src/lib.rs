//! Rust-native Flex/MX component stack built on rustflash-render.
//!
//! 第 0 层核心骨架：基础几何/颜色/事件/样式/失效标志/节点树/生命周期驱动。
//! 当前不直接依赖 rustflash_render，绘制适配层（display）留待后续里程碑。

pub mod core;

pub use crate::core::{
    BuildCtx, ClassRef, ClassRegistry, Color, Component, CssDecl, DirtyFlags, EdgeMetrics, Event,
    EventKind, EventQueue, HAlign, LayoutCtx, Node, NodeId, Px, Rect, ScrollPolicy,
    SimpleFontMetrics, Size, StyleManager, StyleMap, StyleValue, TextMeasurer, Tree, UiRoot,
    VAlign, BoxDirection,
};

pub mod prelude {
    pub use crate::core::{
        BuildCtx, ClassRef, ClassRegistry, Color, Component, CssDecl, DirtyFlags, EdgeMetrics,
        Event, EventKind, EventQueue, HAlign, LayoutCtx, Node, NodeId, Px, Rect, ScrollPolicy,
        SimpleFontMetrics, Size, StyleManager, StyleMap, StyleValue, TextMeasurer, Tree, UiRoot,
        VAlign,
    };
    pub use crate::core::types::BoxDirection;
}

/// 类型化、声明式 UI 接口（受 iced 启发：`Program` / `Element` / `column!` / `row!`）。
pub mod typed_ui;

pub mod display;

pub mod markup;

pub mod mx;

/// Spark（Flex 4）组件库。
pub mod spark;

pub mod flexlib;

/// Legacy `myas3` 工具库移植（linqas 查询、数据绑定、控件扩展、RPC）。
pub mod myas3;

/// Tweener 1.31.74（`caurina.transitions`）移植：缓动引擎与属性快捷方式。
pub mod tweener;
