//! mx.containers.DividedBox / HDividedBox / VDividedBox 与 dividedBoxClasses.BoxDivider。
//!
//! 对齐 Flex SDK `DividedBox.as` 的核心行为：
//! - `direction`：`HDividedBox` 为水平（子级从左到右），`VDividedBox` 为垂直。
//! - `divider_thickness`（样式 `dividerThickness`，默认 3）。
//! - `live_dragging`（默认 false）：拖动时是否实时更新子级尺寸。
//! - `resize_to_content`（默认 false）。
//! - 分隔条数量 `numDividers = max(0, 子级数 - 1)`。
//! - 子级尺寸：优先显式尺寸，其次测量尺寸；多余空间按比例分配。
//! - 交互：在分隔条上按下（MouseDown）开始拖动，抬起（MouseUp）时按位移调整
//!   相邻两子级的尺寸（并夹紧到最小 0）；`drag_divider(index, delta)` 可程序化驱动。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size,
};

/// Flex `DividedBox` 默认分隔条厚度（`dividerThickness` = 3）。
pub const DEFAULT_DIVIDER_THICKNESS: Px = 3.0;

/// `mx.containers.dividedBoxClasses.BoxDivider`：分隔条（可拖动）。
#[derive(Clone, Debug)]
pub struct BoxDivider {
    pub vertical: bool,
    pub thickness: Px,
    pub divider_index: usize,
    pub clicks: usize,
}

impl Default for BoxDivider {
    fn default() -> Self {
        Self::new(true, 0)
    }
}

impl BoxDivider {
    pub fn new(vertical: bool, divider_index: usize) -> Self {
        Self {
            vertical,
            thickness: DEFAULT_DIVIDER_THICKNESS,
            divider_index,
            clicks: 0,
        }
    }
}

impl Component for BoxDivider {
    fn class_name(&self) -> &'static str {
        "mx.containers.dividedBoxClasses.BoxDivider"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).button_mode = true;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        if self.vertical {
            Size::new(self.thickness, 0.0)
        } else {
            Size::new(0.0, self.thickness)
        }
    }
    fn on_event(&mut self, _id: NodeId, _ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[derive(Clone, Debug)]
pub struct DividedBox {
    /// 水平（HDividedBox）= true，垂直（VDividedBox）= false。
    pub horizontal: bool,
    pub divider_thickness: Px,
    pub live_dragging: bool,
    pub resize_to_content: bool,
    /// 子级主轴尺寸缓存（由布局初始化/拖动维护）。
    pub sizes: Vec<Px>,
    /// 正在拖动的分隔条索引。
    pub active_divider: Option<usize>,
    pub drag_origin: Px,
    pub drag_start_sizes: Vec<Px>,
    pub clicks: usize,
    pub layout_count: usize,
}

impl Default for DividedBox {
    fn default() -> Self {
        Self::new(true)
    }
}

impl DividedBox {
    pub fn new(horizontal: bool) -> Self {
        Self {
            horizontal,
            divider_thickness: DEFAULT_DIVIDER_THICKNESS,
            live_dragging: false,
            resize_to_content: false,
            sizes: Vec::new(),
            active_divider: None,
            drag_origin: 0.0,
            drag_start_sizes: Vec::new(),
            clicks: 0,
            layout_count: 0,
        }
    }
    pub fn h() -> Self {
        Self::new(true)
    }
    pub fn v() -> Self {
        Self::new(false)
    }
    pub fn with_divider_thickness(mut self, t: Px) -> Self {
        self.divider_thickness = t.max(0.0);
        self
    }
    pub fn with_sizes(mut self, sizes: Vec<Px>) -> Self {
        self.sizes = sizes;
        self
    }
    pub fn num_dividers(&self) -> usize {
        self.sizes.len().saturating_sub(1)
    }
    fn axis(&self, s: Size) -> Px {
        if self.horizontal {
            s.w
        } else {
            s.h
        }
    }
    /// 分隔条矩形（本地坐标），`i` 为分隔条索引。
    pub fn divider_rect(&self, i: usize) -> Option<(Px, Px, Px, Px)> {
        if i >= self.sizes.len().saturating_sub(1) {
            return None;
        }
        let mut pos: Px = 0.0;
        for s in self.sizes.iter().take(i + 1) {
            pos += *s;
        }
        pos += i as Px * self.divider_thickness;
        if self.horizontal {
            Some((pos, 0.0, self.divider_thickness, f32::NAN))
        } else {
            Some((0.0, pos, f32::NAN, self.divider_thickness))
        }
    }
    /// 命中分隔条索引。
    pub fn divider_at(&self, local_x: Px, local_y: Px) -> Option<usize> {
        let n = self.sizes.len();
        if n < 2 {
            return None;
        }
        let pos = if self.horizontal { local_x } else { local_y };
        let mut acc: Px = 0.0;
        for i in 0..n - 1 {
            acc += self.sizes[i];
            if pos >= acc && pos < acc + self.divider_thickness {
                return Some(i);
            }
            acc += self.divider_thickness;
        }
        None
    }
    /// 拖动分隔条 `i` 位移 `delta`（主轴像素），调整相邻两子级尺寸。
    pub fn drag_divider(&mut self, i: usize, delta: Px) -> bool {
        if i + 1 >= self.sizes.len() {
            return false;
        }
        let a = self.sizes[i] + delta;
        let b = self.sizes[i + 1] - delta;
        if a < 0.0 || b < 0.0 {
            // 夹紧到边界。
            let d = if a < 0.0 { -self.sizes[i] } else { self.sizes[i + 1] };
            self.sizes[i] += d;
            self.sizes[i + 1] -= d;
            return d.abs() > f32::EPSILON;
        }
        self.sizes[i] = a;
        self.sizes[i + 1] = b;
        true
    }
    /// 根据子级首选尺寸初始化 `sizes`。
    fn init_sizes(&mut self, preferred: &[Px], avail: Px) {
        let n = preferred.len();
        let thickness_total = (n.saturating_sub(1)) as Px * self.divider_thickness;
        let usable = (avail - thickness_total).max(0.0);
        let mut sizes = preferred.to_vec();
        let total: Px = sizes.iter().sum();
        if total <= 0.0 {
            sizes = vec![usable / n.max(1) as Px; n];
        } else if total < usable {
            // 多余空间按比例分配给各子级。
            let scale = usable / total;
            sizes = sizes.iter().map(|s| s * scale).collect();
        } else {
            // 超出可用空间：等比压缩。
            let scale = usable / total;
            sizes = sizes.iter().map(|s| s * scale).collect();
        }
        self.sizes = sizes;
    }
}

impl Component for DividedBox {
    fn class_name(&self) -> &'static str {
        if self.horizontal {
            "mx.containers.HDividedBox"
        } else {
            "mx.containers.VDividedBox"
        }
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let children = ctx.tree.node(id).children.clone();
        if self.sizes.len() != children.len() {
            self.sizes.clear();
        }
        let _ = ctx;
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let children = ctx.tree.node(id).children.clone();
        let n = children.len();
        let mut main = 0.0f32;
        let mut cross = 0.0f32;
        for c in children {
            let node = ctx.tree.node(c);
            if !node.visible || !node.include_in_layout {
                continue;
            }
            let s = node.explicit_or_measured();
            main += if self.horizontal { s.w } else { s.h };
            cross = cross.max(if self.horizontal { s.h } else { s.w });
        }
        main += (n.saturating_sub(1)) as Px * self.divider_thickness;
        if self.horizontal {
            Size::new(main, cross)
        } else {
            Size::new(cross, main)
        }
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let children: Vec<NodeId> = ctx.tree
            .node(id)
            .children
            .iter()
            .copied()
            .filter(|c| {
                let n = ctx.tree.node(*c);
                n.visible && n.include_in_layout
            })
            .collect();
        let n = children.len();
        if n == 0 {
            self.sizes.clear();
            return;
        }
        let avail = if self.horizontal { w } else { h };
        if self.sizes.len() != n {
            let preferred: Vec<Px> = children
                .iter()
                .map(|c| {
                    let node = ctx.tree.node(*c);
                    let s = node.explicit_or_measured();
                    if self.horizontal { s.w } else { s.h }
                })
                .collect();
            self.init_sizes(&preferred, avail);
        }
        let thickness_total = (n.saturating_sub(1)) as Px * self.divider_thickness;
        let _ = thickness_total;
        let mut pos: Px = 0.0;
        for (i, c) in children.iter().enumerate() {
            let sz = self.sizes.get(i).copied().unwrap_or(0.0);
            let node = ctx.tree.node_mut(*c);
            if self.horizontal {
                node.pos = (pos, 0.0);
                node.actual = Size::new(sz, h);
            } else {
                node.pos = (0.0, pos);
                node.actual = Size::new(w, sz);
            }
            pos += sz + self.divider_thickness;
        }
        self.layout_count += 1;
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        match ev.kind {
            EventKind::MouseDown => {
                self.clicks += 1;
                if let Some(i) = self.divider_at(ev.local_x, ev.local_y) {
                    self.active_divider = Some(i);
                    self.drag_origin = if self.horizontal { ev.local_x } else { ev.local_y };
                    self.drag_start_sizes = self.sizes.clone();
                }
            }
            EventKind::MouseUp => {
                if let Some(i) = self.active_divider.take() {
                    let pos = if self.horizontal { ev.local_x } else { ev.local_y };
                    let delta = pos - self.drag_origin;
                    // 以拖动开始时的尺寸为基准应用总位移。
                    if !self.drag_start_sizes.is_empty() && self.drag_start_sizes.len() == self.sizes.len() {
                        self.sizes = self.drag_start_sizes.clone();
                    }
                    self.drag_divider(i, delta);
                    ctx.tree
                        .node_mut(id)
                        .dirty
                        .insert(crate::core::DirtyFlags::DISPLAY_LIST);
                }
            }
            EventKind::Click => {
                self.clicks += 1;
                if let Some(i) = self.divider_at(ev.local_x, ev.local_y) {
                    // 点击分隔条：轻微步进（便于无拖动事件的宿主触发）。
                    let delta = 10.0;
                    self.drag_divider(i, delta);
                    ctx.tree
                        .node_mut(id)
                        .dirty
                        .insert(crate::core::DirtyFlags::DISPLAY_LIST);
                }
            }
            _ => {}
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// `mx.containers.HDividedBox`。
pub type HDividedBox = DividedBox;
/// `mx.containers.VDividedBox`。
pub type VDividedBox = DividedBox;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Event, UiRoot};

    #[test]
    fn divided_box_layouts_children_with_dividers() {
        let mut root = UiRoot::new(400.0, 200.0);
        let box_id = root.mount(Some(Box::new(DividedBox::h())), None);
        root.tree.node_mut(box_id).explicit = Size::new(203.0, 100.0);
        let a = root.mount(Some(Box::new(crate::mx::controls::Label::new("A"))), Some(box_id));
        let b = root.mount(Some(Box::new(crate::mx::controls::Label::new("B"))), Some(box_id));
        root.tree.node_mut(a).explicit = Size::new(100.0, 100.0);
        root.tree.node_mut(b).explicit = Size::new(100.0, 100.0);
        root.validate();
        // 200 可用（203 - 3 厚度）：等比 100/100 → 100/100。
        assert_eq!(root.tree.node(a).actual.w, 100.0);
        assert_eq!(root.tree.node(b).actual.w, 100.0);
        assert_eq!(root.tree.node(a).pos, (0.0, 0.0));
        assert_eq!(root.tree.node(b).pos, (103.0, 0.0));
        let d = root
            .component(box_id)
            .and_then(|c| c.as_any())
            .and_then(|x| x.downcast_ref::<DividedBox>())
            .unwrap();
        assert_eq!(d.num_dividers(), 1);
        assert_eq!(d.divider_at(101.0, 10.0), Some(0));
    }

    #[test]
    fn divided_box_drag_moves_divider() {
        let mut root = UiRoot::new(400.0, 200.0);
        let box_id = root.mount(
            Some(Box::new(DividedBox::h().with_sizes(vec![100.0, 100.0]))),
            None,
        );
        root.tree.node_mut(box_id).explicit = Size::new(203.0, 100.0);
        let a = root.mount(Some(Box::new(crate::mx::controls::Label::new("A"))), Some(box_id));
        let b = root.mount(Some(Box::new(crate::mx::controls::Label::new("B"))), Some(box_id));
        root.tree.node_mut(a).explicit = Size::new(100.0, 100.0);
        root.tree.node_mut(b).explicit = Size::new(100.0, 100.0);
        root.validate();
        // 在分隔条 (100..103) 上按下，向右移动 20。
        root.dispatch(Event::with_pointer(EventKind::MouseDown, box_id, 101.0, 10.0));
        root.flush_events();
        root.dispatch(Event::with_pointer(EventKind::MouseUp, box_id, 121.0, 10.0));
        root.flush_events();
        root.validate();
        let d = root
            .component(box_id)
            .and_then(|c| c.as_any())
            .and_then(|x| x.downcast_ref::<DividedBox>())
            .unwrap();
        assert_eq!(d.sizes, vec![120.0, 80.0]);
    }

    #[test]
    fn vertical_divided_box_stacks() {
        let mut root = UiRoot::new(200.0, 300.0);
        let box_id = root.mount(
            Some(Box::new(DividedBox::v().with_sizes(vec![50.0, 50.0]))),
            None,
        );
        root.tree.node_mut(box_id).explicit = Size::new(100.0, 103.0);
        let a = root.mount(Some(Box::new(crate::mx::controls::Label::new("A"))), Some(box_id));
        let b = root.mount(Some(Box::new(crate::mx::controls::Label::new("B"))), Some(box_id));
        root.tree.node_mut(a).explicit = Size::new(100.0, 50.0);
        root.tree.node_mut(b).explicit = Size::new(100.0, 50.0);
        root.validate();
        assert_eq!(root.tree.node(a).pos, (0.0, 0.0));
        assert_eq!(root.tree.node(b).pos, (0.0, 53.0));
        assert_eq!(root.tree.node(b).actual.h, 50.0);
    }
}
