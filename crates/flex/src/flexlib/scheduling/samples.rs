//! flexlib.scheduling.samples：示例数据与交替/实线网格样例查看器。

use super::scheduleClasses::ColoredScheduleEntry;
use super::simple_schedule_entry::SimpleScheduleEntry;
use crate::core::{BuildCtx, Color, Component, LayoutCtx, NodeId, Size};

/// 示例调度数据生成器（对应 `ScheduleData`）。
///
/// 为保证可复现性，这里用线性同余伪随机数代替 AS 的 `Math.random()`。
#[derive(Clone, Debug)]
pub struct ScheduleData {
    seed: u64,
}

impl Default for ScheduleData {
    fn default() -> Self {
        Self::new()
    }
}

impl ScheduleData {
    pub fn new() -> Self {
        Self { seed: 0x9E37_79B9_7F4A_7C15 }
    }

    pub fn with_seed(seed: u64) -> Self {
        Self { seed }
    }

    fn next_u32(&mut self) -> u32 {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.seed >> 32) as u32
    }

    fn random_int(&mut self, max: u32) -> u32 {
        if max == 0 {
            0
        } else {
            self.next_u32() % max
        }
    }

    pub fn create_random_simple_schedule_entries(
        &mut self,
        size: usize,
    ) -> Vec<SimpleScheduleEntry> {
        let mut result = Vec::with_capacity(size);
        for i in 0..size {
            let start = self.random_int(23 * 60) as f32;
            let duration: f32 = 10.0 + self.random_int(120) as f32;
            let mut e = SimpleScheduleEntry::new(format!("Entry {}", i + 1), start, start + duration);
            e.color = Color::from_rgb(0x44, 0x88, 0xCC);
            result.push(e);
        }
        result
    }

    pub fn create_random_colored_schedule_entries(
        &mut self,
        size: usize,
    ) -> Vec<ColoredScheduleEntry> {
        let mut result = Vec::with_capacity(size);
        for i in 0..size {
            let start = self.random_int(23 * 60) as f32;
            let duration: f32 = 10.0 + self.random_int(120) as f32;
            let color = Color::from_rgb(0x99, 0x99, 0x99).add_rgb(self.random_int(0x77_7777));
            result.push(ColoredScheduleEntry::new(
                format!("Entry {}", i + 1),
                start,
                start + duration,
                color,
            ));
        }
        result
    }

    pub fn create_rows_of_random_colored_entries(
        &mut self,
        rows: usize,
        size: usize,
    ) -> Vec<Vec<ColoredScheduleEntry>> {
        let mut result = Vec::with_capacity(rows);
        for _ in 0..rows {
            let mut row = Vec::with_capacity(size);
            for j in 0..size {
                let start = self.random_int(23 * 60) as f32;
                let duration: f32 = 10.0 + self.random_int(60) as f32;
                let color = Color::from_rgb(0x99, 0x99, 0x99).add_rgb(self.random_int(0x77_7777));
                row.push(ColoredScheduleEntry::new(
                    format!("Entry {}", j + 1),
                    start,
                    start + duration,
                    color,
                ));
            }
            result.push(row);
        }
        result
    }

    pub fn create_rows_of_sequential_colored_entries(
        &mut self,
        rows: usize,
        size: usize,
    ) -> Vec<Vec<ColoredScheduleEntry>> {
        let mut result = Vec::with_capacity(rows);
        let mut counter = 0usize;
        for _ in 0..rows {
            let mut row = Vec::with_capacity(size);
            let step = 23.0 * 60.0 / size.max(1) as f32;
            let color = Color::from_rgb(0x99, 0x99, 0x99).add_rgb(self.random_int(0x77_7777));
            for j in 0..size {
                counter += 1;
                let start = step * j as f32;
                let duration: f32 = 30.0 + self.random_int(60) as f32;
                row.push(ColoredScheduleEntry::new(
                    format!("Entry {}", counter),
                    start,
                    start + duration,
                    color,
                ));
            }
            result.push(row);
        }
        result
    }
}

trait ColorAdd {
    fn add_rgb(self, delta: u32) -> Color;
}

impl ColorAdd for Color {
    fn add_rgb(self, delta: u32) -> Color {
        let r = (((self.0 >> 16) & 0xFF) + ((delta >> 16) & 0xFF)).min(255) as u8;
        let g = (((self.0 >> 8) & 0xFF) + ((delta >> 8) & 0xFF)).min(255) as u8;
        let b = ((self.0 & 0xFF) + (delta & 0xFF)).min(255) as u8;
        Color::from_rgb(r, g, b)
    }
}

/// 交替水平线样例查看器：不同行使用交替颜色。
#[derive(Clone, Debug)]
pub struct AlternatingHorizontalLinesViewer {
    pub row_height: f32,
    pub line_count: usize,
    pub colors: [u32; 2],
    pub lines: Vec<(f32, u32)>,
}

impl Default for AlternatingHorizontalLinesViewer {
    fn default() -> Self {
        Self {
            row_height: 22.0,
            line_count: 0,
            colors: [0xDDDDDD, 0x999999],
            lines: Vec::new(),
        }
    }
}

impl AlternatingHorizontalLinesViewer {
    pub fn new(row_height: f32, line_count: usize) -> Self {
        let mut v = Self::default();
        v.row_height = row_height;
        v.set_line_count(line_count);
        v
    }

    pub fn set_line_count(&mut self, count: usize) {
        self.line_count = count;
        self.lines = (0..count)
            .map(|i| (i as f32 * self.row_height, self.colors[i % 2]))
            .collect();
    }

    pub fn measured_size(&self) -> Size {
        Size::new(200.0, self.line_count as f32 * self.row_height)
    }
}

impl Component for AlternatingHorizontalLinesViewer {
    fn class_name(&self) -> &'static str {
        "flexlib.scheduling.samples.AlternatingHorizontalLinesViewer"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        for &(y, color) in &self.lines {
            let child = ctx.tree.add_node("mx.controls.Label");
            let n = ctx.tree.node_mut(child);
            n.pos = (0.0, y);
            n.explicit = Size::new(200.0, 1.0);
            n.measured = n.explicit;
            n.actual = n.explicit;
            n.background_color = Some(Color(color));
            ctx.tree.add_child(id, child);
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
}

/// 实线垂直线样例查看器。
#[derive(Clone, Debug)]
pub struct SolidVerticalLinesViewer {
    pub column_width: f32,
    pub line_count: usize,
    pub color: u32,
    pub lines: Vec<f32>,
}

impl Default for SolidVerticalLinesViewer {
    fn default() -> Self {
        Self { column_width: 30.0, line_count: 0, color: 0x888888, lines: Vec::new() }
    }
}

impl SolidVerticalLinesViewer {
    pub fn new(column_width: f32, line_count: usize) -> Self {
        let mut v = Self::default();
        v.column_width = column_width;
        v.set_line_count(line_count);
        v
    }

    pub fn set_line_count(&mut self, count: usize) {
        self.line_count = count;
        self.lines = (0..count).map(|i| i as f32 * self.column_width).collect();
    }

    pub fn measured_size(&self) -> Size {
        Size::new(self.line_count as f32 * self.column_width, 100.0)
    }
}

impl Component for SolidVerticalLinesViewer {
    fn class_name(&self) -> &'static str {
        "flexlib.scheduling.samples.SolidVerticalLinesViewer"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        for &x in &self.lines {
            let child = ctx.tree.add_node("mx.controls.Label");
            let n = ctx.tree.node_mut(child);
            n.pos = (x, 0.0);
            n.explicit = Size::new(1.0, 100.0);
            n.measured = n.explicit;
            n.actual = n.explicit;
            n.background_color = Some(Color(self.color));
            ctx.tree.add_child(id, child);
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
}
