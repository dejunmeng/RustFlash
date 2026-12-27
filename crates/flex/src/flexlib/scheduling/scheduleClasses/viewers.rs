//! flexlib.scheduling.scheduleClasses.viewers：背景、网格线、条目渲染与选中模型。

use super::converters::Selection;
use super::layout::{BackgroundLayout, BackgroundLayoutItem, EntryLayoutItem};
use super::line_renderers::{
    DottedHorizontalLineRenderer, DottedVerticalLineRenderer, ILineRenderer, Line,
    LineOp, LineRenderer,
};
use crate::core::{Component, LayoutCtx, NodeId, Size};

/// 水平网格线查看器（对应 `HorizontalLinesViewer`）。
#[derive(Clone, Debug)]
pub struct HorizontalLinesViewer {
    pub dotted_grid_lines: bool,
    pub horizontal_grid_line_thickness: f64,
    pub horizontal_grid_line_color: u32,
    pub horizontal_grid_line_alpha: f64,
    pub lines: Vec<(f32, f32)>, // (y, width)
    pub y_position: f32,
}

impl Default for HorizontalLinesViewer {
    fn default() -> Self {
        Self {
            dotted_grid_lines: false,
            horizontal_grid_line_thickness: 1.0,
            horizontal_grid_line_color: 0xCCCCCC,
            horizontal_grid_line_alpha: 1.0,
            lines: Vec::new(),
            y_position: 0.0,
        }
    }
}

impl HorizontalLinesViewer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_lines(&mut self, lines: Vec<(f32, f32)>, y_position: f32) {
        self.lines = lines;
        self.y_position = y_position;
    }

    pub fn update_from_layout(&mut self, layout: &super::layout::HorizontalLinesLayout) {
        self.lines = layout
            .line_items()
            .into_iter()
            .map(|it| (it.y, it.width))
            .collect();
    }

    pub fn line_style(&self) -> Line {
        Line::new(
            self.horizontal_grid_line_thickness,
            self.horizontal_grid_line_color,
            self.horizontal_grid_line_alpha,
        )
    }

    /// 生成当前样式下的绘制指令。
    pub fn render_ops(&self) -> Vec<LineOp> {
        let mut ops = Vec::new();
        let mut renderer: Box<dyn ILineRenderer> = if self.dotted_grid_lines {
            Box::new(DottedHorizontalLineRenderer { line: self.line_style() })
        } else {
            Box::new(LineRenderer { line: self.line_style() })
        };
        for &(y, width) in &self.lines {
            let y = (y - self.y_position) as f64;
            renderer.move_to(&mut ops, 0.0, y);
            renderer.draw_to(&mut ops, width as f64, y);
        }
        ops
    }

    pub fn measured_size(&self) -> Size {
        let w = self.lines.iter().map(|(_, w)| *w).fold(0.0, f32::max);
        let h = self.lines.iter().map(|(y, _)| *y).fold(0.0, f32::max);
        Size::new(w, h)
    }
}

impl Component for HorizontalLinesViewer {
    fn class_name(&self) -> &'static str {
        "flexlib.scheduling.scheduleClasses.viewers.HorizontalLinesViewer"
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
}

/// 垂直网格线查看器（对应 `VerticalLinesViewer`）。
#[derive(Clone, Debug)]
pub struct VerticalLinesViewer {
    pub dotted_grid_lines: bool,
    pub vertical_grid_line_thickness: f64,
    pub vertical_grid_line_color: u32,
    pub vertical_grid_line_alpha: f64,
    pub lines: Vec<(f32, f32)>, // (x, height)
    pub x_position: f32,
}

impl Default for VerticalLinesViewer {
    fn default() -> Self {
        Self {
            dotted_grid_lines: false,
            vertical_grid_line_thickness: 1.0,
            vertical_grid_line_color: 0xCCCCCC,
            vertical_grid_line_alpha: 1.0,
            lines: Vec::new(),
            x_position: 0.0,
        }
    }
}

impl VerticalLinesViewer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_lines(&mut self, lines: Vec<(f32, f32)>, x_position: f32) {
        self.lines = lines;
        self.x_position = x_position;
    }

    pub fn line_style(&self) -> Line {
        Line::new(
            self.vertical_grid_line_thickness,
            self.vertical_grid_line_color,
            self.vertical_grid_line_alpha,
        )
    }

    pub fn render_ops(&self) -> Vec<LineOp> {
        let mut ops = Vec::new();
        let mut renderer: Box<dyn ILineRenderer> = if self.dotted_grid_lines {
            Box::new(DottedVerticalLineRenderer { line: self.line_style() })
        } else {
            Box::new(LineRenderer { line: self.line_style() })
        };
        for &(x, height) in &self.lines {
            let x = (x - self.x_position) as f64;
            renderer.move_to(&mut ops, x, 0.0);
            renderer.draw_to(&mut ops, x, height as f64);
        }
        ops
    }

    pub fn measured_size(&self) -> Size {
        let w = self.lines.iter().map(|(x, _)| *x).fold(0.0, f32::max);
        let h = self.lines.iter().map(|(_, h)| *h).fold(0.0, f32::max);
        Size::new(w, h)
    }
}

impl Component for VerticalLinesViewer {
    fn class_name(&self) -> &'static str {
        "flexlib.scheduling.scheduleClasses.viewers.VerticalLinesViewer"
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
}

/// 背景条目渲染结果。
#[derive(Clone, Debug, PartialEq)]
pub struct BackgroundRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub color: u32,
    pub tooltip: String,
}

/// 背景查看器（对应 `BackgroundViewer`）。
#[derive(Clone, Debug, Default)]
pub struct BackgroundViewer {
    pub layout: Option<BackgroundLayout>,
    pub renderers: Vec<BackgroundRect>,
}

impl BackgroundViewer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, layout: &BackgroundLayout) {
        let x_pos = layout.x_position;
        self.renderers = layout
            .rect_items
            .iter()
            .map(|b| BackgroundRect {
                x: b.x - x_pos,
                y: b.y,
                width: b.width,
                height: b.height,
                color: b.background_color,
                tooltip: b.tooltip.clone(),
            })
            .collect();
        self.layout = Some(layout.clone());
    }

    pub fn measured_size(&self) -> Size {
        let w = self
            .layout
            .as_ref()
            .map(|l| l.content_width as f32)
            .unwrap_or(160.0);
        Size::new(w, 100.0)
    }
}

impl Component for BackgroundViewer {
    fn class_name(&self) -> &'static str {
        "flexlib.scheduling.scheduleClasses.viewers.BackgroundViewer"
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
}

/// 条目渲染描述。
#[derive(Clone, Debug, PartialEq)]
pub struct EntryRenderItem {
    pub entry_index: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub selected: bool,
}

/// 条目查看器（对应 `EntryViewer`）：布局渲染 + 单选/多选。
#[derive(Clone, Debug, Default)]
pub struct EntryViewer {
    pub layout: Option<super::layout::EntryLayout>,
    pub allow_multiple_selection: bool,
    pub renderers: Vec<EntryRenderItem>,
    pub entry_renderer: Option<String>,
    selection: Selection<usize>,
}

impl EntryViewer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_entry_renderer(&mut self, renderer: impl Into<String>) {
        self.entry_renderer = Some(renderer.into());
    }
    pub fn update(&mut self, layout: &super::layout::EntryLayout) {
        let x_pos = layout.x_position;
        let y_pos = layout.y_position;
        self.renderers = layout
            .items
            .iter()
            .map(|it| EntryRenderItem {
                entry_index: it.entry_index,
                x: it.x - x_pos,
                y: it.y - y_pos,
                width: it.width,
                height: it.height,
                selected: self.selection.has_item(&it.entry_index),
            })
            .collect();
        self.layout = Some(layout.clone());
    }

    pub fn selected_item(&self) -> Option<usize> {
        self.selection.selected_item().copied()
    }

    pub fn set_selected_item(&mut self, item: Option<usize>) {
        self.selection.allow_multiple_selection = self.allow_multiple_selection;
        self.selection.set_selected_item(item);
        self.sync_selection_flags();
    }

    pub fn selected_items(&self) -> &[usize] {
        self.selection.selected_items()
    }

    pub fn set_selected_items(&mut self, items: &[usize]) {
        self.selection.allow_multiple_selection = self.allow_multiple_selection;
        self.selection.set_selected_items(items);
        self.sync_selection_flags();
    }

    /// 点击视口坐标 `(x, y)`：命中最上层条目并按 ctrl/shift 决定多选行为。
    pub fn click_at(&mut self, x: f32, y: f32, ctrl: bool, shift: bool) -> Option<usize> {
        self.selection.allow_multiple_selection = self.allow_multiple_selection || ctrl;
        let hit = self
            .renderers
            .iter()
            .rev()
            .find(|r| x >= r.x && x <= r.x + r.width && y >= r.y && y <= r.y + r.height)
            .map(|r| r.entry_index)?;
        if self.allow_multiple_selection && shift {
            if let Some(anchor) = self.selection.selected_item().copied() {
                let (a, b) = if anchor <= hit { (anchor, hit) } else { (hit, anchor) };
                self.selection.allow_multiple_selection = true;
                let items: Vec<usize> = (a..=b).collect();
                self.selection.set_selected_items(&items);
            } else {
                self.selection.add_item(hit);
            }
        } else if self.allow_multiple_selection && ctrl {
            if self.selection.has_item(&hit) {
                self.selection.remove_item(&hit);
            } else {
                self.selection.add_item(hit);
            }
        } else {
            self.selection.allow_multiple_selection = self.allow_multiple_selection;
            self.selection.set_selected_item(Some(hit));
        }
        // 若未允许持续多选，恢复单选模式标记（已保留当前选择结果）。
        self.selection.allow_multiple_selection = self.allow_multiple_selection;
        self.sync_selection_flags();
        Some(hit)
    }

    fn sync_selection_flags(&mut self) {
        let selected = &self.selection;
        for r in &mut self.renderers {
            r.selected = selected.has_item(&r.entry_index);
        }
    }

    pub fn measured_size(&self) -> Size {
        let mut w = 0.0f32;
        let mut h = 0.0f32;
        for r in &self.renderers {
            w = w.max(r.x + r.width);
            h = h.max(r.y + r.height);
        }
        Size::new(w, h)
    }
}

impl Component for EntryViewer {
    fn class_name(&self) -> &'static str {
        "flexlib.scheduling.scheduleClasses.viewers.EntryViewer"
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
}

/// 背景条目布局辅助：把 `BackgroundLayoutItem` 转换为视图矩形。
pub fn background_rect(item: &BackgroundLayoutItem) -> BackgroundRect {
    BackgroundRect {
        x: item.x,
        y: item.y,
        width: item.width,
        height: item.height,
        color: item.background_color,
        tooltip: item.tooltip.clone(),
    }
}

/// 条目布局辅助：从 `EntryLayoutItem` 生成默认渲染项。
pub fn entry_render_item(item: &EntryLayoutItem, selected: bool) -> EntryRenderItem {
    EntryRenderItem {
        entry_index: item.entry_index,
        x: item.x,
        y: item.y,
        width: item.width,
        height: item.height,
        selected,
    }
}
