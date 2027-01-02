//! 保留模式节点。

use super::color::Color;
use super::draw::DrawScene;
use super::invalidate::DirtyFlags;
use super::styles::StyleMap;
use super::types::{BoxDirection, Px, ScrollPolicy, Size};

pub type NodeId = usize;

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub class_name: &'static str,
    /// 类型化视图的稳定 key；同一父节点下的 keyed 子节点通过它匹配。
    pub key: Option<String>,
    /// true 表示由 typed_ui Element 声明的节点，false 表示组件内部创建的节点。
    pub typed_element: bool,
    /// Declaration fingerprint used to skip validation when a view is unchanged.
    pub declaration_hash: u64,
    /// false 的节点是保留在 arena 中的 tombstone。NodeId 永不复用，
    /// 这样 keyed reconciliation 可以安全地保留其他节点的标识。
    pub alive: bool,
    pub parent: Option<NodeId>,
    /// 内容子节点。
    pub children: Vec<NodeId>,
    /// 叠加层子节点（WindowShade header、CanvasButton skin/canvas 等）。
    pub raw_children: Vec<NodeId>,
    pub explicit: Size,
    pub percent: Size,
    pub measured: Size,
    pub min_size: Size,
    pub max_size: Size,
    pub pos: (Px, Px),
    pub actual: Size,
    pub include_in_layout: bool,
    pub visible: bool,
    pub button_mode: bool,
    pub mouse_children: bool,
    pub tab_enabled: bool,
    pub style_name: Option<String>,
    pub style_overrides: StyleMap,
    pub direction: BoxDirection,
    pub h_scroll: ScrollPolicy,
    pub v_scroll: ScrollPolicy,
    pub text: String,
    pub color: Color,
    pub background_color: Option<Color>,
    pub background_alpha: Px,
    pub border_style: Option<String>,
    pub corner_radius: Px,
    /// 控件选中/激活态（CheckBox、列表行、标签页、MDI 窗口等）。
    pub selected: bool,
    /// 自绘组件的矢量绘制场景（None 表示无自绘内容）。
    pub custom_draw: Option<DrawScene>,
    pub dirty: DirtyFlags,
    /// Internal: whether this NodeId is already present in `Tree`'s dirty
    /// validation queue. Prevents duplicate queue entries when `node_mut`
    /// is called repeatedly before the next validate.
    pub(crate) dirty_queued: bool,
}

impl Node {
    pub fn new(class_name: &'static str) -> Self {
        Self {
            class_name,
            key: None,
            typed_element: false,
            declaration_hash: 0,
            alive: true,
            parent: None,
            children: Vec::new(),
            raw_children: Vec::new(),
            explicit: Size::new(f32::NAN, f32::NAN),
            percent: Size::new(f32::NAN, f32::NAN),
            measured: Size::default(),
            min_size: Size::new(f32::NAN, f32::NAN),
            max_size: Size::new(f32::NAN, f32::NAN),
            pos: (0.0, 0.0),
            actual: Size::default(),
            include_in_layout: true,
            visible: true,
            button_mode: false,
            mouse_children: true,
            tab_enabled: true,
            style_name: None,
            style_overrides: StyleMap::new(),
            direction: BoxDirection::Horizontal,
            h_scroll: ScrollPolicy::Auto,
            v_scroll: ScrollPolicy::Auto,
            text: String::new(),
            color: Color::BLACK,
            background_color: None,
            background_alpha: 1.0,
            border_style: None,
            corner_radius: 0.0,
            selected: false,
            custom_draw: None,
            dirty: DirtyFlags::ALL,
            dirty_queued: false,
        }
    }

    pub fn set_explicit_size(&mut self, w: Option<Px>, h: Option<Px>) {
        self.explicit.w = w.unwrap_or(f32::NAN);
        self.explicit.h = h.unwrap_or(f32::NAN);
        self.dirty.insert(DirtyFlags::MEASURE);
    }

    pub fn get_style_value(&self, key: &str) -> Option<&super::styles::StyleValue> {
        self.style_overrides.get(key)
    }

    /// `getExplicitOrMeasuredWidth/Height`
    pub fn explicit_or_measured(&self) -> Size {
        let w = if self.explicit.w.is_finite() { self.explicit.w } else { self.measured.w };
        let h = if self.explicit.h.is_finite() { self.explicit.h } else { self.measured.h };
        Size::new(w, h)
    }
}

impl Default for Node {
    fn default() -> Self {
        Self::new("mx.core.UIComponent")
    }
}
