//! 核心层：基础类型、样式、事件、节点树与生命周期（不依赖 rustflash_render）。

pub mod color;
pub mod component;
pub mod draw;
pub mod events;
pub mod invalidate;
pub mod measure;
pub mod node;
pub mod styles;
pub mod tree;
pub mod types;

pub use color::Color;
pub use component::{BuildCtx, ClassRegistry, Component, LayoutCtx, UiRoot};
pub use draw::{DrawOp, DrawScene};
pub use events::{Event, EventKind, EventQueue};
pub use invalidate::DirtyFlags;
pub use measure::{SimpleFontMetrics, TextMeasurer};
pub use node::{Node, NodeId};
pub use styles::{ClassRef, CssDecl, StyleManager, StyleMap, StyleValue};
pub use tree::Tree;
pub use types::{BoxDirection, EdgeMetrics, HAlign, Px, Rect, ScrollPolicy, Size, VAlign};
