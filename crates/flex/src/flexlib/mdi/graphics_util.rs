//! flexlib.mdi.utils.GraphicsUtil：虚线 / 折线分段工具。

/// 虚线绘制状态，可跨多段折线保持节奏连续。
#[derive(Clone, Debug, PartialEq)]
pub struct DashState {
    pub drawing: bool,
    pub pattern_index: usize,
    pub offset: f64,
    pub style_inited: bool,
}

impl Default for DashState {
    fn default() -> Self {
        Self { drawing: true, pattern_index: 0, offset: 0.0, style_inited: false }
    }
}

impl DashState {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn init(&mut self) {
        *self = Self::default();
    }
}

/// 单段虚线结果 `(x1, y1, x2, y2)`。
pub type DashSegment = (f64, f64, f64, f64, bool);

/// 把一条直线按 pattern（实/虚交替长度）切分为线段。
pub fn dash_line_segments(
    pattern: &[f64],
    state: &mut DashState,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
) -> Vec<DashSegment> {
    let mut out = Vec::new();
    if pattern.is_empty() || pattern.iter().any(|p| *p <= 0.0) {
        return out;
    }
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = (dx * dx + dy * dy).sqrt();
    if len <= f64::EPSILON {
        return out;
    }
    let ux = dx / len;
    let uy = dy / len;
    let t_max = len;
    let mut t = -state.offset;
    let mut drawing = state.drawing;
    let mut pattern_index = state.pattern_index % pattern.len();
    let mut prev = (x0, y0);
    while t < t_max {
        t += pattern[pattern_index];
        let end = t.min(t_max);
        let cur = (x0 + end * ux, y0 + end * uy);
        out.push((prev.0, prev.1, cur.0, cur.1, drawing));
        prev = cur;
        if t >= t_max {
            state.offset = pattern[pattern_index] - (t - t_max);
            state.pattern_index = pattern_index;
            state.drawing = drawing;
            state.style_inited = true;
            break;
        }
        drawing = !drawing;
        pattern_index = (pattern_index + 1) % pattern.len();
    }
    out
}

/// 整条虚线绘制。
pub fn draw_dashed_line(
    pattern: &[f64],
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
) -> Vec<DashSegment> {
    let mut state = DashState::new();
    dash_line_segments(pattern, &mut state, x0, y0, x1, y1)
}

/// 虚线折线绘制：跨段保持虚线节奏。
pub fn draw_dashed_poly_line(
    pattern: &[f64],
    points: &[(f64, f64)],
) -> Vec<DashSegment> {
    let mut state = DashState::new();
    let mut out = Vec::new();
    for pair in points.windows(2) {
        let (x0, y0) = pair[0];
        let (x1, y1) = pair[1];
        out.extend(dash_line_segments(pattern, &mut state, x0, y0, x1, y1));
    }
    out
}

/// 与 Legacy 同名的工具类型。
pub struct GraphicsUtil;

impl GraphicsUtil {
    pub fn draw_dashed_line(
        pattern: &[f64],
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
    ) -> Vec<DashSegment> {
        draw_dashed_line(pattern, x0, y0, x1, y1)
    }

    pub fn draw_dashed_poly_line(
        pattern: &[f64],
        points: &[(f64, f64)],
    ) -> Vec<DashSegment> {
        draw_dashed_poly_line(pattern, points)
    }
}
