//! flexlib.controls.{ScrollableMenu, ScrollableArrowMenu, ScrollablePopUpMenuButton, ScrollableMenuBar}

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size, TextMeasurer,
};
use crate::flexlib::baseClasses::PopUpMenuButtonBase;

/// ScrollableMenu：可滚动的最小菜单（点击选择下一项，维护点击计数）。
pub struct ScrollableMenu {
    pub base: PopUpMenuButtonBase,
    pub max_visible_items: Option<usize>,
    pub scroll_position: usize,
    pub x: Px,
    pub y: Px,
    pub open: bool,
    pub show_root: bool,
    pub vertical_scroll_policy: String,
}

impl ScrollableMenu {
    pub fn new() -> Self {
        Self {
            base: PopUpMenuButtonBase::new(),
            max_visible_items: None,
            scroll_position: 0,
            x: 0.0,
            y: 0.0,
            open: false,
            show_root: true,
            vertical_scroll_policy: "auto".to_string(),
        }
    }
    /// Legacy `createMenu`：以条目创建菜单。
    pub fn create_menu(items: Vec<String>, show_root: bool) -> Self {
        let mut m = Self::new();
        m.base.items = items;
        m.show_root = show_root;
        m
    }
    /// 显示菜单于 `(x, y)`（Legacy `show`）。
    pub fn show(&mut self, x: Px, y: Px) {
        self.x = x;
        self.y = y;
        self.open = true;
    }
    pub fn move_to(&mut self, x: Px, y: Px) {
        self.x = x;
        self.y = y;
    }
    pub fn scroll_by(&mut self, delta: isize) {
        let max_pos = self.base.items.len().saturating_sub(self.visible_count());
        self.scroll_position = (self.scroll_position as isize + delta).clamp(0, max_pos as isize) as usize;
    }
    pub fn with_items(mut self, items: Vec<String>) -> Self {
        self.base.items = items;
        self
    }
    pub fn select(&mut self, index: usize) -> bool {
        self.base.select(index)
    }
    pub fn selected(&self) -> Option<usize> {
        self.base.selected
    }
    pub fn visible_count(&self) -> usize {
        let n = self.base.items.len();
        match self.max_visible_items {
            Some(m) if m < n => m,
            _ => n,
        }
    }
}

impl Default for ScrollableMenu {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for ScrollableMenu {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.ScrollableMenu"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        self.base.setup_items(id, ctx);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let mut s = self.base.measure_base();
        s.h = self.visible_count() as Px * self.base.item_height + self.base.padding * 2.0;
        s
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        // 先按滚动窗口设可见性，再布局：layout_items 只为可见项推进 y，
        // 避免隐藏项占据行高导致可见项错位。
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let visible = i >= self.scroll_position
                && i < self.scroll_position + self.visible_count();
            ctx.tree.node_mut(c).visible = visible;
        }
        self.base.layout_items(id, ctx, w);
        let _ = h;
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.base.clicks += 1;
            // 简化：点击选中下一项，循环
            if !self.base.items.is_empty() {
                let next = match self.base.selected {
                    Some(i) => (i + 1) % self.base.items.len(),
                    None => 0,
                };
                self.base.selected = Some(next);
            }
            self.base.toggle();
            ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// ScrollableArrowMenu：带上下箭头（简化：仅记录是否出现箭头）的可滚动菜单。
pub struct ScrollableArrowMenu {
    pub menu: ScrollableMenu,
    pub arrow_height: Px,
    pub has_up_arrow: bool,
    pub has_down_arrow: bool,
    pub scroll_speed: Px,
    pub scroll_jump: Px,
    pub arrow_scroll_policy: String,
}

impl ScrollableArrowMenu {
    pub fn new() -> Self {
        Self {
            menu: ScrollableMenu::new(),
            arrow_height: 12.0,
            has_up_arrow: false,
            has_down_arrow: false,
            scroll_speed: 80.0,
            scroll_jump: 1.0,
            arrow_scroll_policy: "auto".to_string(),
        }
    }
    pub fn create_menu(items: Vec<String>, show_root: bool) -> Self {
        let mut m = Self::new();
        m.menu = ScrollableMenu::create_menu(items, show_root);
        m.initialize();
        m
    }
    pub fn initialize(&mut self) {
        self.update_arrows();
    }
    pub fn with_items(mut self, items: Vec<String>) -> Self {
        self.menu.base.items = items;
        self
    }
    pub fn update_arrows(&mut self) {
        let total = self.menu.base.items.len();
        let vis = self.menu.visible_count();
        let overflow = total > vis;
        self.has_up_arrow = overflow && self.menu.scroll_position > 0;
        self.has_down_arrow = overflow && self.menu.scroll_position + vis < total;
    }
    pub fn scroll_by(&mut self, delta: isize) {
        let total = self.menu.base.items.len();
        let vis = self.menu.visible_count();
        let max_pos = total.saturating_sub(vis);
        let cur = self.menu.scroll_position as isize + delta;
        self.menu.scroll_position = cur.clamp(0, max_pos as isize) as usize;
        self.update_arrows();
    }
}

impl Default for ScrollableArrowMenu {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for ScrollableArrowMenu {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.ScrollableArrowMenu"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        self.menu.base.setup_items(id, ctx);
        self.update_arrows();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let mut s = self.menu.base.measure_base();
        s.h = self.menu.visible_count() as Px * self.menu.base.item_height + self.menu.base.padding * 2.0;
        if self.has_up_arrow {
            s.h += self.arrow_height;
        }
        if self.has_down_arrow {
            s.h += self.arrow_height;
        }
        s
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        self.update_arrows();
        // 先设可见性，再布局（见 ScrollableMenu 的同名方法）。
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let visible = i >= self.menu.scroll_position
                && i < self.menu.scroll_position + self.menu.visible_count();
            ctx.tree.node_mut(c).visible = visible;
        }
        self.menu.base.layout_items(id, ctx, w);
        // 上箭头出现时为其预留 arrow_height，避免箭头与首项重叠。
        if self.has_up_arrow {
            for c in ctx.tree.node(id).children.clone() {
                let n = ctx.tree.node_mut(c);
                if n.visible {
                    n.pos.1 += self.arrow_height;
                }
            }
        }
        // 绘制器据此决定是否画上下箭头。
        let n = ctx.tree.node_mut(id);
        n.style_overrides.insert("hasUpArrow".into(), crate::core::StyleValue::Bool(self.has_up_arrow));
        n.style_overrides.insert("hasDownArrow".into(), crate::core::StyleValue::Bool(self.has_down_arrow));
        let _ = h;
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.menu.base.clicks += 1;
            self.scroll_by(1);
            self.menu.base.toggle();
            ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// ScrollablePopUpMenuButton：按钮 + 弹出菜单（点击切换 open 状态）。
pub struct ScrollablePopUpMenuButton {
    pub base: PopUpMenuButtonBase,
    pub label: String,
    pub font_size: Px,
}

impl ScrollablePopUpMenuButton {
    pub fn new() -> Self {
        Self { base: PopUpMenuButtonBase::new(), label: String::new(), font_size: 12.0 }
    }
    pub fn with_items(mut self, items: Vec<String>) -> Self {
        self.base.items = items;
        self
    }
    pub fn select(&mut self, index: usize) -> bool {
        self.base.select(index)
    }
}

impl Default for ScrollablePopUpMenuButton {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for ScrollablePopUpMenuButton {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.ScrollablePopUpMenuButton"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        n.text = self.label.clone();
        // 菜单子节点（打开时显示）；提前建好菜单项，避免打开时是空框。
        let menu = ctx.tree.add_node("flexlib.controls.ScrollableMenu");
        ctx.tree.node_mut(menu).visible = false;
        ctx.tree.add_child(id, menu);
        self.base.setup_items(menu, ctx);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let ts = crate::core::SimpleFontMetrics.measure(&self.label, self.font_size);
        let menu_w = self.base.min_width();
        Size::new(ts.w.max(menu_w) + 16.0, ts.h + 12.0)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, h: Px) {
        if let Some(menu) = ctx.tree.node(id).children.first().copied() {
            let size = self.base.measure_base();
            let n = ctx.tree.node_mut(menu);
            n.visible = self.base.open;
            n.pos = (0.0, h);
            n.actual = size;
            // 弹出菜单内逐项布局（打开后即有内容）。
            self.base.layout_items(menu, ctx, size.w);
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.base.clicks += 1;
            self.base.toggle();
            ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// ScrollableMenuBar：水平菜单栏（菜单项横向排列，点击选择）。
/// 总宽超出栏宽时按 `scroll_offset` 横向滚动，超出视口的项被裁剪隐藏，
/// 不再溢出栏外（Legacy `MenuBar` 的滚动视口行为）。
pub struct ScrollableMenuBar {
    pub items: Vec<String>,
    pub selected: Option<usize>,
    pub clicks: usize,
    pub item_height: Px,
    pub padding_x: Px,
    /// 视口左缘对应的内容 x 偏移（≥ 0，钳制于 `max_scroll`）。
    pub scroll_offset: Px,
}

impl ScrollableMenuBar {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            selected: None,
            clicks: 0,
            item_height: 22.0,
            padding_x: 8.0,
            scroll_offset: 0.0,
        }
    }
    pub fn with_items(mut self, items: Vec<String>) -> Self {
        self.items = items;
        self
    }
    pub fn item_width(&self, i: usize) -> Px {
        let label = self.items.get(i).map(|s| s.as_str()).unwrap_or("");
        crate::core::SimpleFontMetrics.measure(label, 12.0).w + self.padding_x * 2.0
    }
    pub fn total_width(&self) -> Px {
        (0..self.items.len()).map(|i| self.item_width(i)).sum()
    }
    /// 在视口宽度 `w` 下的最大滚动偏移。
    pub fn max_scroll(&self, w: Px) -> Px {
        (self.total_width() - w).max(0.0)
    }
    /// 钳制 `scroll_offset` 到 `[0, max_scroll(w)]`。
    pub fn clamp_scroll(&mut self, w: Px) {
        self.scroll_offset = self.scroll_offset.clamp(0.0, self.max_scroll(w));
    }
    /// 相对滚动 `delta` px（正值向右滚动，露出右侧菜单项）。
    pub fn scroll_by(&mut self, delta: Px, w: Px) {
        self.scroll_offset += delta;
        self.clamp_scroll(w);
    }
    /// 视口内可见菜单项的布局：`(索引, 视口内 x, 视口内宽)`，
    /// 仅返回与 `[0, w)` 有交集的项（部分可见项按视口边界裁剪）。
    pub fn visible_layout(&self, w: Px) -> Vec<(usize, Px, Px)> {
        let offset = self.scroll_offset.clamp(0.0, self.max_scroll(w));
        let mut out = Vec::new();
        let mut x = -offset;
        for i in 0..self.items.len() {
            let iw = self.item_width(i);
            let vis_x0 = x.max(0.0);
            let vis_x1 = (x + iw).min(w);
            if vis_x1 > vis_x0 {
                out.push((i, vis_x0, vis_x1 - vis_x0));
            }
            x += iw;
        }
        out
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.items.len() {
            self.selected = Some(index);
            true
        } else {
            false
        }
    }
    pub fn get_menu_at(&self, index: usize) -> Option<&str> {
        self.items.get(index).map(|s| s.as_str())
    }
}

impl Default for ScrollableMenuBar {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for ScrollableMenuBar {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.ScrollableMenuBar"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        let mut x = 0.0f32;
        for (i, item) in self.items.iter().enumerate() {
            let child = ctx.tree.add_node("flexlib.controls.menuClasses.VerticalMenuItemRenderer");
            let w = self.item_width(i);
            let cn = ctx.tree.node_mut(child);
            cn.text = item.clone();
            cn.pos = (x, 0.0);
            cn.explicit = Size::new(w, self.item_height);
            cn.measured = Size::new(w, self.item_height);
            cn.actual = Size::new(w, self.item_height);
            cn.button_mode = true;
            cn.mouse_children = false;
            ctx.tree.add_child(id, child);
            x += w;
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(self.total_width(), self.item_height)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, _h: Px) {
        self.clamp_scroll(w);
        let layout = self.visible_layout(w);
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let n = ctx.tree.node_mut(c);
            // 仅视口内的项可见；部分可见项按视口边界裁剪宽度。
            match layout.iter().find(|(idx, _, _)| *idx == i) {
                Some((_, vx, vw)) => {
                    n.visible = true;
                    n.pos = (*vx, 0.0);
                    n.actual = Size::new(*vw, self.item_height);
                }
                None => {
                    n.visible = false;
                }
            }
            n.selected = self.selected == Some(i);
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            if !self.items.is_empty() {
                self.selected = Some(match self.selected {
                    Some(i) => (i + 1) % self.items.len(),
                    None => 0,
                });
            }
            ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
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

    fn bar() -> ScrollableMenuBar {
        ScrollableMenuBar::new().with_items(vec![
            "File".into(), "Edit".into(), "View".into(), "Insert".into(), "Modify".into(),
            "Text".into(), "Commands".into(), "Control".into(), "Window".into(), "Help".into(),
        ])
    }

    #[test]
    fn visible_layout_clips_to_viewport() {
        let b = bar();
        // 总宽超出 300 时仅返回视口内项，且全部 x + w <= 300。
        assert!(b.total_width() > 300.0, "total {} should overflow 300", b.total_width());
        let layout = b.visible_layout(300.0);
        assert!(!layout.is_empty());
        for (i, x, w) in &layout {
            assert!(*x >= 0.0 && x + *w <= 300.0 + 1e-6, "item {i} out of viewport: {x}+{w}");
            assert!(*w > 0.0);
        }
        // 首项从 0 起；索引连续。
        assert_eq!(layout[0].0, 0);
        assert_eq!(layout[0].1, 0.0);
        for (k, (i, _, _)) in layout.iter().enumerate() {
            assert_eq!(*i, k);
        }
    }

    #[test]
    fn scroll_offset_shifts_visible_window() {
        let mut b = bar();
        let w = 300.0;
        b.scroll_by(1_000.0, w);
        assert_eq!(b.scroll_offset, b.max_scroll(w));
        let layout = b.visible_layout(w);
        // 滚到底：最后一项右缘恰好贴视口右边界。
        let last = layout.last().unwrap();
        assert_eq!(last.0, 9);
        assert!((last.1 + last.2 - w).abs() < 1e-4, "last {last:?} should end at {w}");
        b.scroll_by(-1_000.0, w);
        assert_eq!(b.scroll_offset, 0.0);
        assert_eq!(b.visible_layout(w)[0].0, 0);
    }

    #[test]
    fn visible_layout_fits_when_total_narrower() {
        let mut b = ScrollableMenuBar::new().with_items(vec!["A".into(), "B".into()]);
        b.scroll_by(50.0, 300.0);
        assert_eq!(b.scroll_offset, 0.0, "no scroll needed when all items fit");
        assert_eq!(b.visible_layout(300.0).len(), 2);
    }
}
