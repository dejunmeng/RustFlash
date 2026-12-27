//! flexlib.scheduling.scheduleClasses.lineRenderer：网格线笔触与实线/点线渲染器。

use super::converters::GraphicUtils;

/// 绘制指令（对应 `Graphics.moveTo/lineTo`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineOp {
    MoveTo(f64, f64),
    LineTo(f64, f64),
}

/// 线条样式（对应 `Line`）。
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub weight: f64,
    pub color: u32,
    pub alpha: f64,
}

impl Default for Line {
    fn default() -> Self {
        Self { weight: 1.0, color: 0x000000, alpha: 1.0 }
    }
}

impl Line {
    pub fn new(weight: f64, color: u32, alpha: f64) -> Self {
        Self { weight, color, alpha }
    }

    /// 对应 `apply(g:Graphics)`：记录描边样式。
    pub fn apply(&self, target: &mut Vec<LineOp>) {
        // 样式本身不产生绘制指令，仅为接口对齐保留。
        let _ = target;
    }
}

/// 线条渲染器统一接口。
pub trait ILineRenderer {
    fn style(&self) -> &Line;
    fn move_to(&mut self, ops: &mut Vec<LineOp>, x: f64, y: f64);
    fn draw_to(&mut self, ops: &mut Vec<LineOp>, x: f64, y: f64);
}

/// 实线渲染器。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineRenderer {
    pub line: Line,
}

impl LineRenderer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_style(weight: f64, color: u32, alpha: f64) -> Self {
        Self { line: Line::new(weight, color, alpha) }
    }
}

impl ILineRenderer for LineRenderer {
    fn style(&self) -> &Line {
        &self.line
    }
    fn move_to(&mut self, ops: &mut Vec<LineOp>, x: f64, y: f64) {
        ops.push(LineOp::MoveTo(x, y));
    }
    fn draw_to(&mut self, ops: &mut Vec<LineOp>, x: f64, y: f64) {
        ops.push(LineOp::LineTo(x, y));
    }
}

/// 水平点线渲染器（对应 `DottedHorizontalLineRenderer`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DottedHorizontalLineRenderer {
    pub line: Line,
}

impl DottedHorizontalLineRenderer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_style(weight: f64, color: u32, alpha: f64) -> Self {
        Self { line: Line::new(weight, color, alpha) }
    }
}

impl ILineRenderer for DottedHorizontalLineRenderer {
    fn style(&self) -> &Line {
        &self.line
    }
    fn move_to(&mut self, ops: &mut Vec<LineOp>, x: f64, y: f64) {
        ops.push(LineOp::MoveTo(x, y));
    }
    fn draw_to(&mut self, ops: &mut Vec<LineOp>, x: f64, y: f64) {
        let y = ops
            .iter()
            .rev()
            .find_map(|op| match op {
                LineOp::MoveTo(_, y) => Some(*y),
                _ => None,
            })
            .unwrap_or(y);
        for (x1, y1, x2, y2) in GraphicUtils::draw_dotted_horizontal_line(y, 0.0, x) {
            ops.push(LineOp::MoveTo(x1, y1));
            ops.push(LineOp::LineTo(x2, y2));
        }
    }
}

/// 垂直点线渲染器（对应 `DottedVerticalLineRenderer`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DottedVerticalLineRenderer {
    pub line: Line,
}

impl DottedVerticalLineRenderer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_style(weight: f64, color: u32, alpha: f64) -> Self {
        Self { line: Line::new(weight, color, alpha) }
    }
}

impl ILineRenderer for DottedVerticalLineRenderer {
    fn style(&self) -> &Line {
        &self.line
    }
    fn move_to(&mut self, ops: &mut Vec<LineOp>, x: f64, y: f64) {
        ops.push(LineOp::MoveTo(x, y));
    }
    fn draw_to(&mut self, ops: &mut Vec<LineOp>, x: f64, y: f64) {
        let x = ops
            .iter()
            .rev()
            .find_map(|op| match op {
                LineOp::MoveTo(x, _) => Some(*x),
                _ => None,
            })
            .unwrap_or(x);
        for (x1, y1, x2, y2) in GraphicUtils::draw_dotted_vertical_line(x, 0.0, y) {
            ops.push(LineOp::MoveTo(x1, y1));
            ops.push(LineOp::LineTo(x2, y2));
        }
    }
}
