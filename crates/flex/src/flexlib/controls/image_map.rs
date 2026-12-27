//! flexlib.controls.ImageMap：HTML 式客户端图片热区图（Legacy 继承 `mx:Image`）。
//!
//! 数据模型为 `map: Vec<area>`（见 `area.rs`）；每条 `area` 按 `shape` 画
//! rect / poly / circle，命中时由 `shape_event()` 生成 Legacy 兼容的
//! `ImageMapEvent`（`shapeClick` / `shapeDoubleClick` / `shapeOver` /
//! `shapeOut` / `shapeDown` / `shapeUp`，携带 `href`、`item`、`linkTarget`）。
//! 样式默认值取 Legacy `initStyles` 的实设值（注意文档注释写 outlineAlpha=0，
//! 但 `initStyles` 实际设为 1——此处以实设为准）。
//! 底图 `source` 依赖 `mx:Image` 加载管线，Rust 侧只保留源图尺寸做热区缩放。
//!
//! 兼容：`Hotspot` 矩形 API 仍保留；`add_hotspot()` 会同时登记一条
//! 等价的 rect `area`，`areas` 是热区的单一事实来源，`hotspots` 是其矩形镜像。

use super::area::Area;
use crate::core::{BuildCtx, Component, LayoutCtx, NodeId, Px, Size};
use crate::flexlib::events::ImageMapEvent;

/// 矩形热点（历史 API，保留供宿主/测试使用）。
#[derive(Clone, Debug)]
pub struct Hotspot {
    pub x: Px,
    pub y: Px,
    pub w: Px,
    pub h: Px,
    pub label: String,
}

impl Hotspot {
    pub fn new(x: Px, y: Px, w: Px, h: Px, label: impl Into<String>) -> Self {
        Self { x, y, w, h, label: label.into() }
    }
    fn to_area(&self) -> Area {
        Area::new()
            .with_shape("rect")
            .with_alt(self.label.clone())
            .with_coords(format!("{}, {}, {}, {}", self.x, self.y, self.x + self.w, self.y + self.h))
    }
}

pub struct ImageMap {
    /// 矩形镜像（由 `areas` 的包围盒派生）。
    pub hotspots: Vec<Hotspot>,
    /// 热区单一事实来源（Legacy `_map`）。
    pub areas: Vec<Area>,
    pub src_width: Px,
    pub src_height: Px,
    /// 当前选中的热点索引（点击热点时更新）。
    pub selected: Option<usize>,
    /// 是否显示提示（Legacy 默认 false）。
    pub show_tooltips: bool,
    /// 提示取 `area` 的哪个字段（Legacy 默认 `"alt"`）。
    pub tool_tip_field: String,
    // Legacy initStyles 默认样式
    pub outline_thickness: Px,
    pub outline_color: u32,
    pub outline_alpha: Px,
    pub fill_color: u32,
    pub fill_alpha: Px,
    /// 最近一次形状事件（供宿主轮询；Legacy 为 dispatchEvent）。
    pub last_event: Option<ImageMapEvent>,
    /// 形状事件历史（按派发顺序）。
    pub events: Vec<ImageMapEvent>,
    /// `create_children` 建出的子节点与 `areas` 索引的对应关系。
    child_area_indices: Vec<usize>,
}

impl ImageMap {
    pub fn new() -> Self {
        Self {
            hotspots: Vec::new(),
            areas: Vec::new(),
            src_width: 0.0,
            src_height: 0.0,
            selected: None,
            show_tooltips: false,
            tool_tip_field: "alt".to_string(),
            outline_thickness: 1.0,
            outline_color: 0xFF0000,
            outline_alpha: 1.0,
            fill_color: 0xFF0000,
            fill_alpha: 0.0,
            last_event: None,
            events: Vec::new(),
            child_area_indices: Vec::new(),
        }
    }

    pub fn add_hotspot(&mut self, h: Hotspot) {
        self.areas.push(h.to_area());
        self.sync_hotspots();
    }

    pub fn add_area(&mut self, area: Area) {
        self.areas.push(area);
        self.sync_hotspots();
    }

    /// Legacy `set map(value)`：替换全部热区。
    pub fn set_map(&mut self, areas: Vec<Area>) {
        self.areas = areas;
        self.selected = None;
        self.sync_hotspots();
    }

    pub fn map(&self) -> &[Area] {
        &self.areas
    }

    /// 由 `areas` 的包围盒重建 `hotspots` 镜像。
    fn sync_hotspots(&mut self) {
        self.hotspots = self
            .areas
            .iter()
            .filter_map(|a| {
                a.bounds().map(|(x, y, w, h)| Hotspot::new(x, y, w, h, a.alt.clone()))
            })
            .collect();
    }

    /// 提示文本：`show_tooltips` 为 false 时返回 `None`；
    /// 否则取 `tool_tip_field` 指定的 `area` 字段（未知字段回退 `alt`）。
    pub fn tooltip_for(&self, area: &Area) -> Option<String> {
        if !self.show_tooltips {
            return None;
        }
        Some(match self.tool_tip_field.as_str() {
            "href" => area.href.clone(),
            "target" => area.target.clone(),
            "coords" => area.coords.clone(),
            "shape" => area.shape.clone(),
            _ => area.alt.clone(),
        })
    }

    /// 源坐标命中测试：返回最上层（`areas` 中最后一条）命中的索引。
    pub fn hit_area(&self, source_x: Px, source_y: Px) -> Option<usize> {
        self.areas.iter().rposition(|a| a.contains_point(source_x, source_y))
    }

    /// 实际坐标命中测试：按 `src_*` 与实际宽高做逆缩放后命中。
    pub fn hit_area_at(&self, x: Px, y: Px, actual_w: Px, actual_h: Px) -> Option<usize> {
        if actual_w <= 0.0 || actual_h <= 0.0 {
            return None;
        }
        let sx = if self.src_width > 0.0 { x * self.src_width / actual_w } else { x };
        let sy = if self.src_height > 0.0 { y * self.src_height / actual_h } else { y };
        self.hit_area(sx, sy)
    }

    /// 生成并记录一条形状事件（Legacy `doDispatchEvent` 的 Rust 对应）：
    /// `Click` 事件同时更新 `selected`；未知索引返回 `None`。
    pub fn shape_event(&mut self, index: usize, kind: &str) -> Option<ImageMapEvent> {
        let area = self.areas.get(index)?;
        let ev = ImageMapEvent::from_area(kind, index, area);
        if kind == ImageMapEvent::SHAPE_CLICK {
            self.selected = Some(index);
        }
        self.events.push(ev.clone());
        self.last_event = Some(ev.clone());
        Some(ev)
    }
}

impl Default for ImageMap {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for ImageMap {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.ImageMap"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        // 为每条有包围盒的 area 建一个子节点，用于命中测试/标签布局。
        self.child_area_indices.clear();
        for (i, area) in self.areas.iter().enumerate() {
            let Some((x, y, w, h)) = area.bounds() else {
                continue;
            };
            let child = ctx.tree.add_node("flexlib.controls.ImageMapArea");
            let n = ctx.tree.node_mut(child);
            n.pos = (x, y);
            n.explicit = Size::new(w, h);
            n.measured = Size::new(w, h);
            n.actual = Size::new(w, h);
            n.text = if !area.alt.is_empty() { area.alt.clone() } else { area.href.clone() };
            n.button_mode = true;
            n.mouse_children = false;
            n.tab_enabled = false;
            ctx.tree.add_child(id, child);
            self.child_area_indices.push(i);
        }
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let mut w = self.src_width;
        let mut h = self.src_height;
        for c in ctx.tree.node(id).children.clone() {
            let n = ctx.tree.node(c);
            w = w.max(n.pos.0 + n.actual.w);
            h = h.max(n.pos.1 + n.actual.h);
        }
        Size::new(w, h)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: f32, h: f32) {
        // 热点按源图尺寸缩放到实际区域（源尺寸未知时保持原坐标）。
        let sx = if self.src_width > 0.0 { w / self.src_width } else { 1.0 };
        let sy = if self.src_height > 0.0 { h / self.src_height } else { 1.0 };
        for (k, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let Some(&area_idx) = self.child_area_indices.get(k) else {
                continue;
            };
            if let Some((x, y, aw, ah)) = self.areas.get(area_idx).and_then(|a| a.bounds()) {
                let n = ctx.tree.node_mut(c);
                n.pos = (x * sx, y * sy);
                n.actual = Size::new(aw * sx, ah * sy);
                n.selected = self.selected == Some(area_idx);
            }
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}