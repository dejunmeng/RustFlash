//! flexlib.controls.area：图片热区数据模型（Legacy 小写 `area`，`[ExcludeClass]` 动态 POJO）。
//!
//! Legacy 只有五个 `String` 字段：`href` / `alt` / `coords`（逗号分隔坐标串）/
//! `target` / `shape`，无方法；由 `ImageMap` 消费并作为 `ImageMapEvent.item` 回传。
//! Rust 保留这五个字段与单一 `coords` 串，并补上形状几何（解析/包围盒/命中），
//! 以便 `ImageMap` 做 rect/poly/circle 绘制与命中测试。仍实现 `Component`
//! （挂载时按几何取尺寸、点击计数），但定位是数据优先：几何由 `bounds()`/
//! `contains_point()` 决定，`coords` 保持 Legacy 的原始字符串。

use crate::core::{BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size};

pub const AREA_MIN_SIZE: Px = 10.0;

/// Legacy 类名（小写）。注册表同时保留历史别名 `flexlib.controls.Area`。
pub const LEGACY_CLASS_NAME: &str = "flexlib.controls.area";

/// 形状分类（Legacy `ImageMap.drawShapes` 的 `shape.toLowerCase()` 分派）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShapeKind {
    Rect,
    Poly,
    Circle,
    /// 未知/缺省形状：Legacy 不绘制任何图形。
    Unknown,
}

impl ShapeKind {
    pub fn parse(shape: &str) -> Self {
        match shape.trim().to_ascii_lowercase().as_str() {
            "rect" => ShapeKind::Rect,
            "poly" => ShapeKind::Poly,
            "circle" => ShapeKind::Circle,
            _ => ShapeKind::Unknown,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub href: String,
    pub alt: String,
    /// 逗号分隔坐标串，如 `"85,11,133,11,..."`（Legacy 单一 String）。
    pub coords: String,
    pub target: String,
    /// `"rect"` / `"poly"` / `"circle"`（大小写不敏感）。
    pub shape: String,
    /// 挂载为组件时的点击计数（Legacy 纯数据类无此字段）。
    pub clicks: usize,
}

impl Area {
    pub fn new() -> Self {
        Self {
            href: String::new(),
            alt: String::new(),
            coords: String::new(),
            target: String::new(),
            shape: String::new(),
            clicks: 0,
        }
    }

    pub fn with_coords(mut self, coords: impl Into<String>) -> Self {
        self.coords = coords.into();
        self
    }
    pub fn with_shape(mut self, shape: impl Into<String>) -> Self {
        self.shape = shape.into();
        self
    }
    pub fn with_href(mut self, href: impl Into<String>) -> Self {
        self.href = href.into();
        self
    }
    pub fn with_alt(mut self, alt: impl Into<String>) -> Self {
        self.alt = alt.into();
        self
    }
    pub fn with_target(mut self, target: impl Into<String>) -> Self {
        self.target = target.into();
        self
    }

    pub fn shape_kind(&self) -> ShapeKind {
        ShapeKind::parse(&self.shape)
    }

    /// 解析 `coords` 为浮点数列表；无法解析的 token 被跳过（Legacy 直接按数值使用）。
    pub fn coords_values(&self) -> Vec<f32> {
        self.coords
            .split(',')
            .filter_map(|t| t.trim().parse::<f32>().ok())
            .collect()
    }

    /// 形状顶点：
    /// - rect：4 角 `(x1,y1) (x2,y1) (x2,y2) (x1,y2)`；
    /// - poly：成对坐标，奇数尾元忽略（Legacy `drawPoly` 对奇数 coords 会越界）；
    /// - circle：圆心单点；未知形状：空。
    pub fn points(&self) -> Vec<(Px, Px)> {
        let v = self.coords_values();
        match self.shape_kind() {
            ShapeKind::Rect => {
                if v.len() >= 4 {
                    vec![(v[0], v[1]), (v[2], v[1]), (v[2], v[3]), (v[0], v[3])]
                } else {
                    Vec::new()
                }
            }
            ShapeKind::Poly => v.chunks_exact(2).map(|p| (p[0], p[1])).collect(),
            ShapeKind::Circle => {
                if v.len() >= 3 {
                    vec![(v[0], v[1])]
                } else {
                    Vec::new()
                }
            }
            ShapeKind::Unknown => Vec::new(),
        }
    }

    /// 形状包围盒 `(x, y, w, h)`（源坐标系）；坐标不足时返回 `None`。
    pub fn bounds(&self) -> Option<(Px, Px, Px, Px)> {
        let v = self.coords_values();
        match self.shape_kind() {
            ShapeKind::Rect => {
                if v.len() < 4 {
                    return None;
                }
                let (x1, y1, x2, y2) = (v[0], v[1], v[2], v[3]);
                Some((x1.min(x2), y1.min(y2), (x2 - x1).abs(), (y2 - y1).abs()))
            }
            ShapeKind::Poly => {
                let pts = self.points();
                if pts.len() < 2 {
                    return None;
                }
                let min_x = pts.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
                let max_x = pts.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
                let min_y = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
                let max_y = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
                Some((min_x, min_y, max_x - min_x, max_y - min_y))
            }
            ShapeKind::Circle => {
                if v.len() < 3 {
                    return None;
                }
                let r = v[2].max(0.0);
                Some((v[0] - r, v[1] - r, 2.0 * r, 2.0 * r))
            }
            ShapeKind::Unknown => None,
        }
    }

    /// 命中测试（源坐标系）：rect/circle 含边界；poly 用偶数射线法。
    pub fn contains_point(&self, x: Px, y: Px) -> bool {
        let v = self.coords_values();
        match self.shape_kind() {
            ShapeKind::Rect => {
                if v.len() < 4 {
                    return false;
                }
                x >= v[0].min(v[2]) && x <= v[0].max(v[2]) && y >= v[1].min(v[3]) && y <= v[1].max(v[3])
            }
            ShapeKind::Circle => {
                if v.len() < 3 {
                    return false;
                }
                let dx = x - v[0];
                let dy = y - v[1];
                dx * dx + dy * dy <= v[2].max(0.0) * v[2].max(0.0)
            }
            ShapeKind::Poly => {
                let pts = self.points();
                if pts.len() < 3 {
                    return false;
                }
                // 向 +x 射线与多边形边的交点数奇偶决定内外。
                let mut inside = false;
                let mut j = pts.len() - 1;
                for i in 0..pts.len() {
                    let (xi, yi) = pts[i];
                    let (xj, yj) = pts[j];
                    if (yi > y) != (yj > y) {
                        let x_at_y = xi + (y - yi) * (xj - xi) / (yj - yi);
                        if x < x_at_y {
                            inside = !inside;
                        }
                    }
                    j = i;
                }
                inside
            }
            ShapeKind::Unknown => false,
        }
    }

    pub fn measured_size(&self) -> Size {
        match self.bounds() {
            Some((_, _, w, h)) if w > 0.0 && h > 0.0 => Size::new(w, h),
            _ => Size::new(AREA_MIN_SIZE, AREA_MIN_SIZE),
        }
    }
}

impl Default for Area {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for Area {
    fn class_name(&self) -> &'static str {
        LEGACY_CLASS_NAME
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = if !self.alt.is_empty() {
            self.alt.clone()
        } else {
            self.href.clone()
        };
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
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