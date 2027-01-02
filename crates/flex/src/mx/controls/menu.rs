//! mx.controls.Menu / MenuBar / PopUpButton / PopUpMenuButton。
//!
//! 对齐 Flex SDK 行为：
//! - `Menu`：`items`（`MenuItem` 树）、`selectedIndex`、`open`（展开态）、
//!   `showIcon`、`hideOnSelect`；点击条目选中并派发 `change`/`itemClick`；
//!   带子项的条目展开子菜单（`open_submenu`），`expandItem`/`collapseItem`。
//! - `MenuBar`：`menus`（每个下拉菜单的条目）、`selectedIndex`（选中的顶级菜单）、
//!   `open_menu`（已展开的顶级菜单索引）；点击顶级项展开该菜单，点击下拉条目选中。
//! - `PopUpButton`：`label`、`open`（弹出层可见）、`pop_up_width`/`pop_up_height`、
//!   `open()`/`close()`，派发 `open`/`close`。
//! - `PopUpMenuButton`：在 `PopUpButton` 基础上带菜单条目（`dataProvider`），
//!   点击展开/收起，选择条目后关闭并派发 `change`。
//!
//! 绘制沿用 `DrawOp`，无 AWV2 依赖。

use crate::core::{
    BuildCtx, Component, DrawOp, DrawScene, Event, EventKind, LayoutCtx, NodeId, Px,
    SimpleFontMetrics, Size, TextMeasurer,
};

/// 菜单条目垂直内边距。
pub const ITEM_VPAD: Px = 4.0;
/// 菜单条目水平内边距。
pub const ITEM_HPAD: Px = 8.0;
/// 菜单条目图标列宽。
pub const ICON_COL: Px = 18.0;
/// 菜单条高度。
pub const BAR_HEIGHT: Px = 24.0;

/// `mx.controls.Menu` 的数据项（对应 Flex 的 `Menu` dataProvider 项）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuItem {
    pub label: String,
    pub enabled: bool,
    pub toggled: bool,
    pub separator: bool,
    pub children: Vec<MenuItem>,
}

impl MenuItem {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            enabled: true,
            toggled: false,
            separator: false,
            children: Vec::new(),
        }
    }
    pub fn separator() -> Self {
        Self {
            label: "-".to_string(),
            enabled: true,
            toggled: false,
            separator: true,
            children: Vec::new(),
        }
    }
    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }
    pub fn toggled(mut self) -> Self {
        self.toggled = true;
        self
    }
    pub fn with_children(mut self, children: Vec<MenuItem>) -> Self {
        self.children = children;
        self
    }
    pub fn is_branch(&self) -> bool {
        !self.children.is_empty()
    }
}

fn item_height() -> Px {
    let m = SimpleFontMetrics.measure("Ag", 12.0);
    m.h + ITEM_VPAD * 2.0
}

fn item_width(item: &MenuItem) -> Px {
    let m = SimpleFontMetrics.measure(&item.label, 12.0);
    m.w + ITEM_HPAD * 2.0 + ICON_COL + if item.is_branch() { 14.0 } else { 0.0 }
}

/// 绘制一组菜单条目，返回绘制指令（相对原点）。
fn draw_menu_items(
    ops: &mut Vec<DrawOp>,
    items: &[MenuItem],
    x: Px,
    y: Px,
    width: Px,
    selected: Option<usize>,
    open_submenu: Option<usize>,
) -> Px {
    let row_h = item_height();
    let mut cy = y;
    for (i, item) in items.iter().enumerate() {
        if item.separator {
            ops.push(DrawOp::Line {
                x1: x + 4.0,
                y1: cy + row_h * 0.5,
                x2: x + width - 4.0,
                y2: cy + row_h * 0.5,
                width: 1.0,
                color: 0xFFB0B0B0,
            });
        } else {
            if selected == Some(i) && item.enabled {
                ops.push(DrawOp::Rect {
                    x,
                    y: cy,
                    w: width,
                    h: row_h,
                    fill: Some(0xFF3F7FC1),
                    border: None,
                });
            }
            let text_color = if !item.enabled {
                0xFF9A9A9A
            } else if selected == Some(i) {
                0xFFFFFFFF
            } else {
                0xFF1A1A1A
            };
            if item.toggled {
                ops.push(DrawOp::Text {
                    pivot_x: 0.0,
                    pivot_y: 0.0,
                    offset_x: x + 4.0,
                    offset_y: cy + ITEM_VPAD,
                    text: "✓".to_string(),
                    w: 12.0,
                    h: SimpleFontMetrics.measure("✓", 12.0).h,
                    size: 12.0,
                    color: text_color,
                    angle_deg: 0.0,
                });
            }
            ops.push(DrawOp::Text {
                pivot_x: 0.0,
                pivot_y: 0.0,
                offset_x: x + ICON_COL,
                offset_y: cy + ITEM_VPAD,
                text: item.label.clone(),
                w: SimpleFontMetrics.measure(&item.label, 12.0).w + 2.0,
                h: SimpleFontMetrics.measure("Ag", 12.0).h,
                size: 12.0,
                color: text_color,
                angle_deg: 0.0,
            });
            if item.is_branch() {
                let ax = x + width - 12.0;
                let ay = cy + row_h * 0.5;
                let arrow = if open_submenu == Some(i) {
                    0xFF1A1A1A
                } else {
                    text_color
                };
                let _ = arrow;
                ops.push(DrawOp::Polygon {
                    points: vec![
                        (ax, ay - 4.0),
                        (ax + 6.0, ay),
                        (ax, ay + 4.0),
                    ],
                    color: text_color,
                });
            }
        }
        cy += row_h;
    }
    cy
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub items: Vec<MenuItem>,
    pub selected_index: Option<usize>,
    pub open: bool,
    pub show_icon: bool,
    pub hide_on_select: bool,
    pub enabled: bool,
    pub font_size: Px,
    /// 展开的子菜单条目索引。
    pub open_submenu: Option<usize>,
    /// 子菜单选中索引。
    pub submenu_selected: Option<usize>,
    pub clicks: usize,
    pub changes: usize,
    pub item_clicks: usize,
}

impl Default for Menu {
    fn default() -> Self {
        Self::new()
    }
}

impl Menu {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            selected_index: None,
            open: false,
            show_icon: true,
            hide_on_select: true,
            enabled: true,
            font_size: 12.0,
            open_submenu: None,
            submenu_selected: None,
            clicks: 0,
            changes: 0,
            item_clicks: 0,
        }
    }
    pub fn with_items(mut self, items: Vec<MenuItem>) -> Self {
        self.items = items;
        self
    }
    /// 打开菜单（对应 `Menu.show()`）。
    pub fn show(&mut self) {
        self.open = true;
    }
    /// 关闭菜单（对应 `Menu.hide()`）。
    pub fn hide(&mut self) {
        self.open = false;
        self.open_submenu = None;
        self.submenu_selected = None;
    }
    pub fn selected_item(&self) -> Option<&MenuItem> {
        self.selected_index.and_then(|i| self.items.get(i))
    }
    /// 展开指定条目（对应 `expandItem`）。
    pub fn expand_item(&mut self, index: usize) -> bool {
        let ok = self.items.get(index).is_some_and(|it| it.is_branch());
        if ok {
            self.open_submenu = Some(index);
        }
        ok
    }
    /// 折叠指定条目（对应 `collapseItem`）。
    pub fn collapse_item(&mut self, index: usize) -> bool {
        if self.open_submenu == Some(index) {
            self.open_submenu = None;
            self.submenu_selected = None;
            true
        } else {
            false
        }
    }
    /// 选中索引（程序化）；返回是否发生变化。
    pub fn select(&mut self, index: Option<usize>) -> bool {
        let next = index.filter(|i| *i < self.items.len());
        if next != self.selected_index {
            self.selected_index = next;
            self.changes += 1;
            true
        } else {
            false
        }
    }
    fn row_at(&self, local_y: Px) -> Option<usize> {
        let row_h = item_height();
        if row_h <= 0.0 {
            return None;
        }
        let idx = (local_y.max(0.0) / row_h).floor() as usize;
        (idx < self.items.len()).then_some(idx)
    }
}

impl Component for Menu {
    fn class_name(&self) -> &'static str {
        "mx.controls.Menu"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        n.background_color = Some(crate::core::Color::WHITE);
        n.border_style = Some("solid".into());
        n.visible = self.open;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.visible = self.open;
        n.text = self.selected_item().map(|it| it.label.clone()).unwrap_or_default();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let w = self
            .items
            .iter()
            .map(item_width)
            .fold(60.0f32, f32::max);
        Size::new(w, self.items.len().max(1) as Px * item_height())
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let mut ops: Vec<DrawOp> = Vec::new();
        ops.push(DrawOp::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
            fill: Some(0xFFFFFFFF),
            border: Some((0xFF9A9A9A, 1.0)),
        });
        draw_menu_items(
            &mut ops,
            &self.items,
            1.0,
            1.0,
            (w - 2.0).max(0.0),
            self.selected_index,
            self.open_submenu,
        );
        // 子菜单
        if let Some(si) = self.open_submenu {
            if let Some(item) = self.items.get(si) {
                if !item.children.is_empty() {
                    let row_h = item_height();
                    let sub_x = w;
                    let sub_y = 1.0 + si as Px * row_h;
                    let sub_w = item
                        .children
                        .iter()
                        .map(item_width)
                        .fold(60.0f32, f32::max);
                    let sub_h = item.children.len() as Px * row_h;
                    ops.push(DrawOp::Rect {
                        x: sub_x,
                        y: sub_y,
                        w: sub_w,
                        h: sub_h,
                        fill: Some(0xFFFFFFFF),
                        border: Some((0xFF9A9A9A, 1.0)),
                    });
                    draw_menu_items(
                        &mut ops,
                        &item.children,
                        sub_x + 1.0,
                        sub_y + 1.0,
                        (sub_w - 2.0).max(0.0),
                        self.submenu_selected,
                        None,
                    );
                }
            }
        }
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if !self.enabled || ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        // 点击在子菜单区域？
        if let Some(si) = self.open_submenu {
            if let Some(item) = self.items.get(si) {
                let row_h = item_height();
                let sub_y = 1.0 + si as Px * row_h;
                if ev.local_x >= {
                    let n = ctx.tree.node(id);
                    n.actual.w
                } {
                    let y = ev.local_y - sub_y;
                    if y >= 0.0 {
                        let idx = (y / row_h).floor() as usize;
                        if idx < item.children.len() && !item.children[idx].separator {
                            self.submenu_selected = Some(idx);
                            self.item_clicks += 1;
                            self.changes += 1;
                            if self.hide_on_select {
                                self.hide();
                            }
                        }
                    }
                    ctx.tree
                        .node_mut(id)
                        .dirty
                        .insert(crate::core::DirtyFlags::DISPLAY_LIST);
                    return;
                }
            }
        }
        if let Some(idx) = self.row_at(ev.local_y) {
            let is_sep = self.items[idx].separator;
            let enabled = self.items[idx].enabled;
            let branch = self.items[idx].is_branch();
            if is_sep || !enabled {
                return;
            }
            self.item_clicks += 1;
            if branch {
                if self.open_submenu == Some(idx) {
                    self.collapse_item(idx);
                } else {
                    self.open_submenu = Some(idx);
                    self.submenu_selected = None;
                }
            } else {
                self.selected_index = Some(idx);
                self.changes += 1;
                if self.hide_on_select {
                    self.hide();
                }
            }
            ctx.tree
                .node_mut(id)
                .dirty
                .insert(crate::core::DirtyFlags::DISPLAY_LIST);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// `mx.controls.MenuBar`：顶级菜单条 + 下拉菜单。
#[derive(Clone, Debug)]
pub struct MenuBar {
    /// 每个顶级菜单的条目列表（对应 Flex 的 `menus` / `dataProvider`）。
    pub menus: Vec<Vec<MenuItem>>,
    /// 顶级菜单标签（为空时取 menus[i] 的第 0 项标签）。
    pub labels: Vec<String>,
    pub selected_index: Option<usize>,
    /// 当前展开的下拉菜单索引。
    pub open_menu: Option<usize>,
    /// 下拉菜单中选中的条目索引。
    pub selected_item_index: Option<usize>,
    pub enabled: bool,
    pub font_size: Px,
    pub clicks: usize,
    pub changes: usize,
    pub item_clicks: usize,
}

impl Default for MenuBar {
    fn default() -> Self {
        Self::new()
    }
}

impl MenuBar {
    pub fn new() -> Self {
        Self {
            menus: Vec::new(),
            labels: Vec::new(),
            selected_index: None,
            open_menu: None,
            selected_item_index: None,
            enabled: true,
            font_size: 12.0,
            clicks: 0,
            changes: 0,
            item_clicks: 0,
        }
    }
    /// 由标签快速构建（每个标签一个空菜单）。
    pub fn with_labels<I, S>(mut self, labels: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for l in labels {
            self.labels.push(l.into());
            self.menus.push(Vec::new());
        }
        self
    }
    pub fn with_menus(mut self, menus: Vec<Vec<MenuItem>>) -> Self {
        self.menus = menus;
        self
    }
    pub fn menu_labels(&self) -> Vec<String> {
        if !self.labels.is_empty() {
            self.labels.clone()
        } else {
            self.menus
                .iter()
                .map(|items| {
                    items
                        .first()
                        .map(|it| it.label.clone())
                        .unwrap_or_else(|| "Menu".to_string())
                })
                .collect()
        }
    }
    fn label_width(&self, label: &str) -> Px {
        SimpleFontMetrics.measure(label, self.font_size).w + 24.0
    }
    fn total_width(&self) -> Px {
        self.menu_labels().iter().map(|l| self.label_width(l)).sum()
    }
    fn top_index_at(&self, local_x: Px) -> Option<usize> {
        let mut x = 0.0;
        for (i, l) in self.menu_labels().iter().enumerate() {
            let w = self.label_width(l);
            if local_x >= x && local_x < x + w {
                return Some(i);
            }
            x += w;
        }
        None
    }
    /// 展开指定顶级菜单。
    pub fn open_menu_at(&mut self, index: usize) -> bool {
        if index < self.menus.len() {
            self.open_menu = Some(index);
            self.selected_index = Some(index);
            self.changes += 1;
            true
        } else {
            false
        }
    }
    pub fn close_menu(&mut self) {
        self.open_menu = None;
        self.selected_item_index = None;
    }
}

impl Component for MenuBar {
    fn class_name(&self) -> &'static str {
        "mx.controls.MenuBar"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        let labels = self.menu_labels();
        let mut x = 0.0f32;
        for (i, l) in labels.iter().enumerate() {
            let child = ctx.tree.add_node("mx.controls.Label");
            let w = self.label_width(l);
            let cn = ctx.tree.node_mut(child);
            cn.text = l.clone();
            cn.pos = (x, 0.0);
            cn.explicit = Size::new(w, BAR_HEIGHT);
            cn.measured = Size::new(w, BAR_HEIGHT);
            cn.actual = Size::new(w, BAR_HEIGHT);
            cn.selected = self.selected_index == Some(i);
            ctx.tree.add_child(id, child);
            x += w;
        }
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self
            .selected_index
            .and_then(|i| self.menu_labels().get(i).cloned())
            .unwrap_or_default();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let w = self.total_width().max(80.0);
        let h = if let Some(oi) = self.open_menu {
            let items = self.menus.get(oi).map(|v| v.len()).unwrap_or(0);
            BAR_HEIGHT + items as Px * item_height()
        } else {
            BAR_HEIGHT
        };
        Size::new(w, h)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, _h: Px) {
        let labels = self.menu_labels();
        let mut x = 0.0f32;
        let mut ops: Vec<DrawOp> = Vec::new();
        ops.push(DrawOp::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h: BAR_HEIGHT,
            fill: Some(0xFFF0F0F0),
            border: Some((0xFFB0B0B0, 1.0)),
        });
        for (i, l) in labels.iter().enumerate() {
            let lw = self.label_width(l);
            let selected = self.selected_index == Some(i) || self.open_menu == Some(i);
            if selected {
                ops.push(DrawOp::Rect {
                    x,
                    y: 0.0,
                    w: lw,
                    h: BAR_HEIGHT,
                    fill: Some(0xFF3F7FC1),
                    border: None,
                });
            }
            let m = SimpleFontMetrics.measure(l, self.font_size);
            ops.push(DrawOp::Text {
                pivot_x: 0.0,
                pivot_y: 0.0,
                offset_x: x + (lw - m.w) * 0.5,
                offset_y: (BAR_HEIGHT - m.h) * 0.5,
                text: l.clone(),
                w: m.w + 2.0,
                h: m.h,
                size: self.font_size,
                color: if selected { 0xFFFFFFFF } else { 0xFF1A1A1A },
                angle_deg: 0.0,
            });
            x += lw;
        }
        // 同步顶级标签节点位置/选中态。
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let lw = labels
                .get(i)
                .map(|l| self.label_width(l))
                .unwrap_or(0.0);
            let n = ctx.tree.node_mut(c);
            n.actual = Size::new(lw, BAR_HEIGHT);
            n.selected = self.selected_index == Some(i) || self.open_menu == Some(i);
            n.visible = false; // 由 custom_draw 统一绘制
        }
        // 下拉菜单
        if let Some(oi) = self.open_menu {
            if let Some(items) = self.menus.get(oi) {
                let mut mx = 0.0f32;
                for (i, l) in labels.iter().enumerate() {
                    if i == oi {
                        break;
                    }
                    mx += self.label_width(l);
                }
                let menu_w = items.iter().map(item_width).fold(90.0f32, f32::max);
                let menu_h = items.len() as Px * item_height();
                if !items.is_empty() {
                    ops.push(DrawOp::Rect {
                        x: mx,
                        y: BAR_HEIGHT,
                        w: menu_w,
                        h: menu_h,
                        fill: Some(0xFFFFFFFF),
                        border: Some((0xFF9A9A9A, 1.0)),
                    });
                    draw_menu_items(
                        &mut ops,
                        items,
                        mx + 1.0,
                        BAR_HEIGHT + 1.0,
                        (menu_w - 2.0).max(0.0),
                        self.selected_item_index,
                        None,
                    );
                }
            }
        }
        let n = ctx.tree.node_mut(id);
        n.custom_draw = Some(DrawScene::new(ops));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if !self.enabled || ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        if ev.local_y < BAR_HEIGHT {
            if let Some(idx) = self.top_index_at(ev.local_x) {
                if self.open_menu == Some(idx) {
                    self.close_menu();
                    self.changes += 1;
                } else if self.open_menu_at(idx) {
                    // 已计入 changes
                }
                ctx.tree
                    .node_mut(id)
                    .dirty
                    .insert(crate::core::DirtyFlags::DISPLAY_LIST);
            }
        } else if let Some(oi) = self.open_menu {
            let mut mx = 0.0f32;
            for (i, l) in self.menu_labels().iter().enumerate() {
                if i == oi {
                    break;
                }
                mx += self.label_width(l);
            }
            let row_h = item_height();
            if let Some(items) = self.menus.get(oi) {
                if ev.local_x >= mx {
                    let y = ev.local_y - BAR_HEIGHT - 1.0;
                    let idx = (y.max(0.0) / row_h).floor() as usize;
                    if idx < items.len() && !items[idx].separator && items[idx].enabled {
                        self.selected_item_index = Some(idx);
                        self.item_clicks += 1;
                        self.changes += 1;
                        self.close_menu();
                    }
                }
            }
            ctx.tree
                .node_mut(id)
                .dirty
                .insert(crate::core::DirtyFlags::DISPLAY_LIST);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// `mx.controls.PopUpButton`：带弹出层的按钮。
#[derive(Clone, Debug)]
pub struct PopUpButton {
    pub label: String,
    pub open: bool,
    pub enabled: bool,
    pub pop_up_width: Px,
    pub pop_up_height: Px,
    pub font_size: Px,
    /// 弹出内容条目（简化执行：弹出层显示这些条目）。
    pub items: Vec<MenuItem>,
    pub selected_index: Option<usize>,
    pub clicks: usize,
    pub changes: usize,
    pub open_events: usize,
    pub close_events: usize,
}

impl Default for PopUpButton {
    fn default() -> Self {
        Self::new("")
    }
}

impl PopUpButton {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            open: false,
            enabled: true,
            pop_up_width: 120.0,
            pop_up_height: 80.0,
            font_size: 12.0,
            items: Vec::new(),
            selected_index: None,
            clicks: 0,
            changes: 0,
            open_events: 0,
            close_events: 0,
        }
    }
    pub fn with_items(mut self, items: Vec<MenuItem>) -> Self {
        self.items = items;
        self
    }
    /// 打开弹出层。
    pub fn open_popup(&mut self) {
        if !self.open {
            self.open = true;
            self.open_events += 1;
        }
    }
    /// 关闭弹出层。
    pub fn close_popup(&mut self) {
        if self.open {
            self.open = false;
            self.close_events += 1;
        }
    }
    fn arrow_x(&self) -> Px {
        // 文本右侧的三角箭头区。
        SimpleFontMetrics.measure(&self.label, self.font_size).w + 10.0
    }
}

impl Component for PopUpButton {
    fn class_name(&self) -> &'static str {
        "mx.controls.PopUpButton"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.button_mode = true;
        n.mouse_children = false;
        n.background_color = Some(crate::core::Color::WHITE);
        n.border_style = Some("solid".into());
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.selected = self.open;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let m = SimpleFontMetrics.measure(&self.label, self.font_size);
        Size::new((m.w + 32.0).max(60.0), m.h + 10.0)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let mut ops: Vec<DrawOp> = Vec::new();
        ops.push(DrawOp::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
            fill: Some(0xFFF5F5F5),
            border: Some((0xFF9A9A9A, 1.0)),
        });
        let m = SimpleFontMetrics.measure(&self.label, self.font_size);
        ops.push(DrawOp::Text {
            pivot_x: 0.0,
            pivot_y: 0.0,
            offset_x: 8.0,
            offset_y: (h - m.h) * 0.5,
            text: self.label.clone(),
            w: m.w + 2.0,
            h: m.h,
            size: self.font_size,
            color: if self.enabled { 0xFF1A1A1A } else { 0xFF9A9A9A },
            angle_deg: 0.0,
        });
        let ax = (w - 12.0).max(8.0);
        let ay = h * 0.5;
        ops.push(DrawOp::Polygon {
            points: vec![(ax, ay - 3.0), (ax + 8.0, ay - 3.0), (ax + 4.0, ay + 3.0)],
            color: 0xFF1A1A1A,
        });
        // 弹出层
        if self.open {
            let ph = if self.items.is_empty() {
                self.pop_up_height
            } else {
                self.items.len() as Px * item_height()
            };
            ops.push(DrawOp::Rect {
                x: 0.0,
                y: h,
                w: self.pop_up_width,
                h: ph,
                fill: Some(0xFFFFFFFF),
                border: Some((0xFF9A9A9A, 1.0)),
            });
            if self.items.is_empty() {
                ops.push(DrawOp::Text {
                    pivot_x: 0.0,
                    pivot_y: 0.0,
                    offset_x: 8.0,
                    offset_y: h + 8.0,
                    text: "(popUp)".to_string(),
                    w: 60.0,
                    h: 14.0,
                    size: 11.0,
                    color: 0xFF666666,
                    angle_deg: 0.0,
                });
            } else {
                draw_menu_items(
                    &mut ops,
                    &self.items,
                    1.0,
                    h + 1.0,
                    (self.pop_up_width - 2.0).max(0.0),
                    self.selected_index,
                    None,
                );
            }
        }
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if !self.enabled || ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        let (w, h) = {
            let n = ctx.tree.node(id);
            (n.actual.w, n.actual.h)
        };
        if self.open && ev.local_y >= h {
            // 点击弹出条目
            let row_h = item_height();
            let idx = ((ev.local_y - h - 1.0).max(0.0) / row_h).floor() as usize;
            if idx < self.items.len() && !self.items[idx].separator && self.items[idx].enabled {
                self.selected_index = Some(idx);
                self.changes += 1;
                self.close_popup();
            }
            ctx.tree
                .node_mut(id)
                .dirty
                .insert(crate::core::DirtyFlags::DISPLAY_LIST);
            return;
        }
        if ev.local_x <= w && ev.local_y <= h {
            if self.open {
                self.close_popup();
            } else {
                self.open_popup();
            }
            ctx.tree
                .node_mut(id)
                .dirty
                .insert(crate::core::DirtyFlags::DISPLAY_LIST);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// `mx.controls.PopUpMenuButton`：PopUpButton + 菜单数据。
#[derive(Clone, Debug)]
pub struct PopUpMenuButton {
    pub label: String,
    pub open: bool,
    pub enabled: bool,
    pub items: Vec<MenuItem>,
    pub selected_index: Option<usize>,
    pub show_root_icon: bool,
    pub font_size: Px,
    pub clicks: usize,
    pub changes: usize,
    pub item_clicks: usize,
    pub open_events: usize,
    pub close_events: usize,
}

impl Default for PopUpMenuButton {
    fn default() -> Self {
        Self::new()
    }
}

impl PopUpMenuButton {
    pub fn new() -> Self {
        Self {
            label: String::new(),
            open: false,
            enabled: true,
            items: Vec::new(),
            selected_index: None,
            show_root_icon: true,
            font_size: 12.0,
            clicks: 0,
            changes: 0,
            item_clicks: 0,
            open_events: 0,
            close_events: 0,
        }
    }
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }
    pub fn with_items(mut self, items: Vec<MenuItem>) -> Self {
        self.items = items;
        self
    }
    pub fn open_popup(&mut self) {
        if !self.open {
            self.open = true;
            self.open_events += 1;
        }
    }
    pub fn close_popup(&mut self) {
        if self.open {
            self.open = false;
            self.close_events += 1;
        }
    }
}

impl Component for PopUpMenuButton {
    fn class_name(&self) -> &'static str {
        "mx.controls.PopUpMenuButton"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.selected = self.open;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let m = SimpleFontMetrics.measure(&self.label, self.font_size);
        Size::new((m.w + 32.0).max(60.0), m.h + 10.0)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let mut ops: Vec<DrawOp> = Vec::new();
        ops.push(DrawOp::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
            fill: Some(0xFFF5F5F5),
            border: Some((0xFF9A9A9A, 1.0)),
        });
        let m = SimpleFontMetrics.measure(&self.label, self.font_size);
        ops.push(DrawOp::Text {
            pivot_x: 0.0,
            pivot_y: 0.0,
            offset_x: 8.0,
            offset_y: (h - m.h) * 0.5,
            text: self.label.clone(),
            w: m.w + 2.0,
            h: m.h,
            size: self.font_size,
            color: if self.enabled { 0xFF1A1A1A } else { 0xFF9A9A9A },
            angle_deg: 0.0,
        });
        let ax = (w - 12.0).max(8.0);
        let ay = h * 0.5;
        ops.push(DrawOp::Polygon {
            points: vec![(ax, ay - 3.0), (ax + 8.0, ay - 3.0), (ax + 4.0, ay + 3.0)],
            color: 0xFF1A1A1A,
        });
        if self.open && !self.items.is_empty() {
            let menu_w = self.items.iter().map(item_width).fold(90.0f32, f32::max);
            let menu_h = self.items.len() as Px * item_height();
            ops.push(DrawOp::Rect {
                x: 0.0,
                y: h,
                w: menu_w,
                h: menu_h,
                fill: Some(0xFFFFFFFF),
                border: Some((0xFF9A9A9A, 1.0)),
            });
            draw_menu_items(
                &mut ops,
                &self.items,
                1.0,
                h + 1.0,
                (menu_w - 2.0).max(0.0),
                self.selected_index,
                None,
            );
        }
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if !self.enabled || ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        let (w, h) = {
            let n = ctx.tree.node(id);
            (n.actual.w, n.actual.h)
        };
        if self.open && ev.local_y >= h {
            let row_h = item_height();
            let idx = ((ev.local_y - h - 1.0).max(0.0) / row_h).floor() as usize;
            if idx < self.items.len() && !self.items[idx].separator && self.items[idx].enabled {
                self.selected_index = Some(idx);
                self.item_clicks += 1;
                self.changes += 1;
                self.close_popup();
            }
            ctx.tree
                .node_mut(id)
                .dirty
                .insert(crate::core::DirtyFlags::DISPLAY_LIST);
            return;
        }
        if ev.local_x <= w && ev.local_y <= h {
            if self.open {
                self.close_popup();
            } else {
                self.open_popup();
            }
            ctx.tree
                .node_mut(id)
                .dirty
                .insert(crate::core::DirtyFlags::DISPLAY_LIST);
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
    fn menu_click_selects_and_hides() {
        let mut root = UiRoot::new(300.0, 200.0);
        let id = root.mount(
            Some(Box::new(Menu::new().with_items(vec![
                MenuItem::new("Open"),
                MenuItem::separator(),
                MenuItem::new("Save"),
                MenuItem::new("Hidden").disabled(),
            ]))),
            None,
        );
        root.tree.node_mut(id).explicit = Size::new(120.0, 100.0);
        root.validate();
        // 菜单初始隐藏 → 但节点点击仍按本地坐标计算（事件直接派发）。
        root.dispatch(Event::with_pointer(EventKind::Click, id, 20.0, 5.0));
        root.flush_events();
        let menu = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<Menu>())
            .unwrap();
        assert_eq!(menu.selected_index, Some(0));
        assert_eq!(menu.changes, 1);
        assert!(!menu.open);
    }

    #[test]
    fn menu_branch_expands_submenu() {
        let mut menu = Menu::new().with_items(vec![
            MenuItem::new("File").with_children(vec![MenuItem::new("New"), MenuItem::new("Open")]),
            MenuItem::new("Edit"),
        ]);
        assert!(menu.expand_item(0));
        assert_eq!(menu.open_submenu, Some(0));
        assert!(menu.collapse_item(0));
        assert_eq!(menu.open_submenu, None);
    }

    #[test]
    fn menu_bar_opens_menu() {
        let mut root = UiRoot::new(400.0, 200.0);
        let id = root.mount(
            Some(Box::new(MenuBar::new().with_menus(vec![
                vec![MenuItem::new("New"), MenuItem::new("Open")],
                vec![MenuItem::new("Undo"), MenuItem::new("Redo")],
            ]))),
            None,
        );
        root.tree.node_mut(id).explicit = Size::new(300.0, 100.0);
        root.validate();
        root.dispatch(Event::with_pointer(EventKind::Click, id, 10.0, 10.0));
        root.flush_events();
        let bar = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<MenuBar>())
            .unwrap();
        assert_eq!(bar.open_menu, Some(0));
        assert_eq!(bar.selected_index, Some(0));
    }

    #[test]
    fn popup_menu_button_toggles_and_selects() {
        let mut root = UiRoot::new(300.0, 200.0);
        let id = root.mount(
            Some(Box::new(
                PopUpMenuButton::new()
                    .with_label("Actions")
                    .with_items(vec![MenuItem::new("Copy"), MenuItem::new("Paste")]),
            )),
            None,
        );
        root.tree.node_mut(id).explicit = Size::new(100.0, 24.0);
        root.validate();
        root.dispatch(Event::with_pointer(EventKind::Click, id, 10.0, 10.0));
        root.flush_events();
        let b = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<PopUpMenuButton>())
            .unwrap();
        assert!(b.open);
        assert_eq!(b.open_events, 1);
        // 点击下拉第一项
        root.dispatch(Event::with_pointer(EventKind::Click, id, 10.0, 24.0 + 5.0));
        root.flush_events();
        let b = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<PopUpMenuButton>())
            .unwrap();
        assert_eq!(b.selected_index, Some(0));
        assert!(!b.open);
        assert_eq!(b.close_events, 1);
    }
}
