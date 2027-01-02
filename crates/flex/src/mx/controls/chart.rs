//! mx.charts.*：轻量数据图表（ColumnChart / LineChart / AreaChart / BarChart /
//! PieChart / PlotChart / BubbleChart / CandlestickChart / HLOCChart /
//! CartesianChart / Chart）。
//!
//! 数据来自 MXML `dataProvider`（行 = 字符串/数字单元格），系列字段来自
//! `<mx:series><mx:ColumnSeries yField="..."/></mx:series>`。绘制复用
//! `DrawOp`（柱状、折线、饼图、坐标轴、网格、图例与标题），后端无关。

use crate::core::{
    BuildCtx, Color, Component, DrawOp, DrawScene, LayoutCtx, NodeId, SimpleFontMetrics, Size,
    TextMeasurer,
};
use crate::mx::charts::{AxisBase, AxisPlacement};

fn argb(c: u32) -> u32 {
    0xFF00_0000 | (c & 0x00FF_FFFF)
}

fn text_op(text: impl Into<String>, x: f32, y: f32, size: f32, color: u32) -> DrawOp {
    let text = text.into();
    let m = SimpleFontMetrics.measure(&text, size);
    DrawOp::Text {
        pivot_x: 0.0,
        pivot_y: 0.0,
        offset_x: x,
        offset_y: y,
        text,
        w: (m.w + 4.0).max(4.0),
        h: (m.h + 2.0).max(6.0),
        size,
        color,
        angle_deg: 0.0,
    }
}

fn text_centered_op(text: impl Into<String>, cx: f32, y: f32, size: f32, color: u32) -> DrawOp {
    let text = text.into();
    let m = SimpleFontMetrics.measure(&text, size);
    text_op(text, cx - m.w * 0.5, y, size, color)
}

#[derive(Clone, Debug, Default)]
pub struct ChartSeriesSpec {
    pub name: String,
    pub field: String,
    pub color: Option<u32>,
}

/// 图表呈现风格（由类名决定）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartStyle {
    Pie,
    Line,
    Area,
    Column,
    HorizontalBar,
    Scatter,
    Bubble,
    Candlestick,
    Hloc,
}

/// 笛卡尔坐标图的呈现方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrueKind {
    Line,
    Area,
    Column,
}

#[derive(Clone, Debug)]
pub struct Chart {
    pub class: &'static str,
    pub title: String,
    pub background: Color,
    /// 数据行：每行是单元格文本（首列常为分类标签）。
    pub rows: Vec<Vec<String>>,
    /// 系列定义（yField / field / name / color）。
    pub series_specs: Vec<ChartSeriesSpec>,
    /// 可选数值 Y 轴配置（提供则用其区间与刻度代替自动 nice 区间）。
    pub y_axis: Option<AxisBase>,
    /// 可选分类 X 轴配置（控制标签位置与标题）。
    pub x_axis: Option<AxisBase>,
}

impl Chart {
    pub fn new(class: &'static str) -> Self {
        Self {
            class,
            title: String::new(),
            background: Color(0xFFFFFFFF),
            rows: Vec::new(),
            series_specs: Vec::new(),
            y_axis: None,
            x_axis: None,
        }
    }

    /// 设置 Y 轴（数值轴）配置。
    pub fn with_y_axis(mut self, axis: AxisBase) -> Self {
        self.y_axis = Some(axis);
        self
    }

    /// 设置 X 轴（分类轴）配置。
    pub fn with_x_axis(mut self, axis: AxisBase) -> Self {
        self.x_axis = Some(axis);
        self
    }

    /// 依据 Y 轴配置或数据求值域 `(min, max)` 及刻度值。
    pub fn value_range(&self, values: impl Iterator<Item = f64>) -> (f64, f64, Vec<f64>) {
        let mut data_min = f64::INFINITY;
        let mut data_max = f64::NEG_INFINITY;
        for v in values {
            if v.is_finite() {
                data_min = data_min.min(v);
                data_max = data_max.max(v);
            }
        }
        if !data_min.is_finite() {
            data_min = 0.0;
            data_max = 1.0;
        }
        match &self.y_axis {
            Some(ax) => {
                let (mn, mx) = ax.computed_range(data_min, data_max);
                let ticks = ax.tick_values(mn, mx);
                (mn, mx, ticks)
            }
            None => {
                let hi = nice_max(data_max.max(-data_min));
                let ticks: Vec<f64> = (0..=4).map(|i| hi * i as f64 / 4.0).collect();
                (0.0, hi, ticks)
            }
        }
    }

    /// 直接按分类 + 数值序列设置数据（Rust API）。
    pub fn with_series(mut self, name: impl Into<String>, categories: Vec<String>, values: Vec<f64>) -> Self {
        if self.rows.is_empty() {
            for (i, c) in categories.into_iter().enumerate() {
                let v = values.get(i).copied().unwrap_or(0.0);
                self.rows.push(vec![c, format!("{}", v)]);
            }
        }
        self.series_specs.push(ChartSeriesSpec {
            name: name.into(),
            field: String::new(),
            color: None,
        });
        self
    }

    /// 解析后得到 (分类标签, 数值系列列表)。无显式 series 时取数值列。
    fn resolved(&self) -> (Vec<String>, Vec<(String, Vec<f64>, u32)>) {
        const PALETTE: [u32; 6] = [
            0x4A90E2, 0x5CB85C, 0xF0AD4E, 0x9B59B6, 0xE2574C, 0x1ABC9C,
        ];
        let numeric_cols = self.numeric_columns();
        let mut cats: Vec<String> = Vec::new();
        for (ri, row) in self.rows.iter().enumerate() {
            let label = row
                .iter()
                .find(|c| c.trim().parse::<f64>().is_err() && !c.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| format!("{}", ri + 1));
            cats.push(label);
        }
        let mut out = Vec::new();
        if !self.series_specs.is_empty() {
            for (si, spec) in self.series_specs.iter().enumerate() {
                let values = self.values_for_field(&spec.field, si);
                let color = spec.color.map(argb).unwrap_or(PALETTE[si % PALETTE.len()]);
                out.push((spec.name.clone(), values, color));
            }
        } else if !numeric_cols.is_empty() {
            for (si, &col) in numeric_cols.iter().enumerate() {
                let values: Vec<f64> = self
                    .rows
                    .iter()
                    .map(|r| r.get(col).and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0))
                    .collect();
                let name = if self.rows.first().map(|r| r.len()).unwrap_or(0) > 2 {
                    format!("Series {}", si + 1)
                } else {
                    self.title.clone()
                };
                out.push((name, values, PALETTE[si % PALETTE.len()]));
            }
        }
        (cats, out)
    }

    fn numeric_columns(&self) -> Vec<usize> {
        let max_cols = self.rows.iter().map(|r| r.len()).max().unwrap_or(0);
        let mut cols = Vec::new();
        for c in 0..max_cols {
            let vals: Vec<f64> = self
                .rows
                .iter()
                .filter_map(|r| r.get(c).and_then(|s| s.trim().parse::<f64>().ok()))
                .collect();
            if !vals.is_empty() {
                cols.push(c);
            }
        }
        cols
    }

    fn values_for_field(&self, field: &str, fallback_series: usize) -> Vec<f64> {
        let field = field.trim();
        let numeric_cols = self.numeric_columns();
        if !field.is_empty() {
            // 首行可能是表头（文本行），按表头名匹配列。
            if let Some(header) = self.rows.first() {
                if let Some(col) = header.iter().position(|h| h.trim() == field) {
                    return self
                        .rows
                        .iter()
                        .skip(1)
                        .map(|r| r.get(col).and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0))
                        .collect();
                }
            }
            if let Ok(col) = field.parse::<usize>() {
                if numeric_cols.contains(&col) {
                    return self
                        .rows
                        .iter()
                        .map(|r| r.get(col).and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0))
                        .collect();
                }
            }
        }
        let col = numeric_cols
            .get(fallback_series)
            .or_else(|| numeric_cols.first())
            .copied();
        match col {
            Some(c) => self
                .rows
                .iter()
                .map(|r| r.get(c).and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0))
                .collect(),
            None => Vec::new(),
        }
    }

    fn is_pie(&self) -> bool {
        self.class.contains("Pie")
    }

    fn is_line(&self) -> bool {
        self.class.contains("Line")
    }

    fn is_column(&self) -> bool {
        self.class.contains("Column") || self.class.contains("Cartesian")
    }

    /// 由类名推导呈现风格。
    pub fn style(&self) -> ChartStyle {
        if self.class.contains("Pie") {
            ChartStyle::Pie
        } else if self.class.contains("Area") {
            ChartStyle::Area
        } else if self.class.contains("BarChart") {
            ChartStyle::HorizontalBar
        } else if self.class.contains("Bubble") {
            ChartStyle::Bubble
        } else if self.class.contains("Plot") {
            ChartStyle::Scatter
        } else if self.class.contains("Candlestick") {
            ChartStyle::Candlestick
        } else if self.class.contains("HLOC") {
            ChartStyle::Hloc
        } else if self.class.contains("Line") {
            ChartStyle::Line
        } else {
            ChartStyle::Column
        }
    }

    fn build_ops(&self, w: f32, h: f32) -> Vec<DrawOp> {
        let mut ops = Vec::new();
        let w = w.max(20.0);
        let h = h.max(20.0);
        // 标题
        if !self.title.is_empty() {
            ops.push(text_op(self.title.clone(), 10.0, 4.0, 12.0, 0xFF22_2222));
        }
        let (cats, series) = self.resolved();
        if series.is_empty() || cats.is_empty() {
            ops.push(text_centered_op(
                "No data",
                w * 0.5,
                h * 0.5 - 7.0,
                12.0,
                0xFF88_8888,
            ));
            return ops;
        }
        match self.style() {
            ChartStyle::Pie => self.build_pie(&mut ops, w, h, &cats, &series[0]),
            ChartStyle::Line => self.build_cartesian(&mut ops, w, h, &cats, &series, TrueKind::Line),
            ChartStyle::Area => self.build_cartesian(&mut ops, w, h, &cats, &series, TrueKind::Area),
            ChartStyle::Column => {
                let _ = self.is_column();
                self.build_cartesian(&mut ops, w, h, &cats, &series, TrueKind::Column)
            }
            ChartStyle::HorizontalBar => self.build_horizontal_bar(&mut ops, w, h, &cats, &series),
            ChartStyle::Scatter | ChartStyle::Bubble => {
                self.build_scatter(&mut ops, w, h, &cats, &series, self.style() == ChartStyle::Bubble)
            }
            ChartStyle::Candlestick | ChartStyle::Hloc => {
                self.build_ohlc(&mut ops, w, h, &cats, &series, self.style() == ChartStyle::Candlestick)
            }
        }
        ops
    }

    fn build_pie(
        &self,
        ops: &mut Vec<DrawOp>,
        w: f32,
        h: f32,
        cats: &[String],
        series: &(String, Vec<f64>, u32),
    ) {
        const PIE_COLORS: [u32; 6] = [0x4A90E2, 0x5CB85C, 0xF0AD4E, 0x9B59B6, 0xE2574C, 0x1ABC9C];
        let vals: Vec<f64> = series.1.iter().map(|v| v.abs()).collect();
        let total: f64 = vals.iter().sum();
        if total <= 0.0 {
            ops.push(text_centered_op("No data", w * 0.5, h * 0.5 - 7.0, 12.0, 0xFF88_8888));
            return;
        }
        let legend_w = (w * 0.34).clamp(70.0, 150.0);
        let area_w = (w - legend_w - 16.0).max(40.0);
        let top = if self.title.is_empty() { 8.0 } else { 24.0 };
        let area_h = (h - top - 10.0).max(30.0);
        let cx = 8.0 + area_w * 0.5;
        let cy = top + area_h * 0.5;
        let r = area_w.min(area_h) * 0.44;
        let mut angle = -std::f64::consts::FRAC_PI_2;
        for (i, &v) in vals.iter().enumerate() {
            let frac = v / total;
            let sweep = frac * std::f64::consts::TAU;
            let color = 0xFF00_0000 | PIE_COLORS[i % PIE_COLORS.len()];
            if frac >= 0.9999 {
                ops.push(DrawOp::Circle {
                    cx,
                    cy,
                    r,
                    fill: Some(color),
                    border: Some((0xFF_FF_FFFF, 1.0)),
                });
            } else if sweep > 0.0001 {
                let steps = ((sweep / std::f64::consts::TAU) * 72.0).ceil().max(4.0) as usize;
                let mut pts = vec![(cx, cy)];
                for s in 0..=steps {
                    let a = angle + sweep * (s as f64 / steps as f64);
                    pts.push((cx + (a.cos() * r as f64) as f32, cy + (a.sin() * r as f64) as f32));
                }
                ops.push(DrawOp::Polygon { points: pts, color });
            }
            angle += sweep;
        }
        // 图例
        let lx = 8.0 + area_w + 8.0;
        let mut ly = top + 2.0;
        let row_h = 16.0f32;
        let max_rows = ((h - top - 8.0) / row_h).floor().max(1.0) as usize;
        for (i, cat) in cats.iter().enumerate().take(max_rows) {
            let color = 0xFF00_0000 | PIE_COLORS[i % PIE_COLORS.len()];
            ops.push(DrawOp::Rect {
                x: lx,
                y: ly + 2.0,
                w: 10.0,
                h: 10.0,
                fill: Some(color),
                border: Some((0xFF99_9999, 0.6)),
            });
            ops.push(text_op(cat.clone(), lx + 14.0, ly, 11.0, 0xFF33_3333));
            ly += row_h;
        }
    }

    /// 水平条形图（BarChart）。
    fn build_horizontal_bar(
        &self,
        ops: &mut Vec<DrawOp>,
        w: f32,
        h: f32,
        cats: &[String],
        series: &[(String, Vec<f64>, u32)],
    ) {
        let top = if self.title.is_empty() { 12.0 } else { 28.0 };
        let left = 56.0f32.min(w * 0.32);
        let right = 12.0f32;
        let bottom = 20.0f32;
        let px0 = left;
        let py0 = top;
        let px1 = (w - right).max(px0 + 20.0);
        let py1 = (h - bottom).max(py0 + 20.0);
        let plot_w = px1 - px0;
        let plot_h = py1 - py0;
        let max_val = series
            .iter()
            .flat_map(|s| s.1.iter())
            .map(|v| v.abs())
            .fold(0.0f64, f64::max);
        let x_max = nice_max(max_val);
        let grid = 0xFFE6_EA_F0;
        let axis = 0xFF8A_96_A6;
        let label_color = 0xFF55_606C;
        for i in 0..=4 {
            let t = i as f32 / 4.0;
            let x = px0 + plot_w * t;
            ops.push(DrawOp::Line {
                x1: x,
                y1: py0,
                x2: x,
                y2: py1,
                width: 1.0,
                color: if i == 0 { axis } else { grid },
            });
            let val = x_max * t as f64;
            let text = format_value(val);
            ops.push(text_centered_op(text, x, py1 + 4.0, 10.0, label_color));
        }
        ops.push(DrawOp::Line {
            x1: px0,
            y1: py1,
            x2: px1,
            y2: py1,
            width: 1.0,
            color: axis,
        });
        let n = cats.len().max(1);
        let slot = plot_h / n as f32;
        for (i, cat) in cats.iter().enumerate() {
            let cy = py0 + slot * i as f32 + slot * 0.5;
            let m = SimpleFontMetrics.measure(cat, 10.0);
            ops.push(text_op(cat.clone(), (px0 - 5.0 - m.w).max(2.0), cy - m.h * 0.5, 10.0, label_color));
        }
        let s_count = series.len().max(1);
        let group_h = slot * 0.72;
        let bar_h = (group_h / s_count as f32).max(2.0);
        for (si, (_, values, color)) in series.iter().enumerate() {
            for (i, &v) in values.iter().enumerate() {
                let frac = ((v.abs() / x_max).clamp(0.0, 1.0)) as f32;
                let bw = (plot_w * frac).max(if v.abs() > 0.0 { 1.0 } else { 0.0 });
                let gy = py0 + slot * i as f32 + (slot - group_h) * 0.5;
                let y = gy + bar_h * si as f32;
                ops.push(DrawOp::Rect {
                    x: px0,
                    y,
                    w: bw,
                    h: (bar_h - 1.0).max(1.0),
                    fill: Some(*color),
                    border: Some((0xFF2A_5A90, 0.8)),
                });
            }
        }
    }

    /// 散点/气泡图（PlotChart / BubbleChart）。
    fn build_scatter(
        &self,
        ops: &mut Vec<DrawOp>,
        w: f32,
        h: f32,
        cats: &[String],
        series: &[(String, Vec<f64>, u32)],
        bubble: bool,
    ) {
        let top = if self.title.is_empty() { 12.0 } else { 28.0 };
        let left = 42.0f32.min(w * 0.28);
        let right = 12.0f32;
        let bottom = 24.0f32;
        let px0 = left;
        let py0 = top;
        let px1 = (w - right).max(px0 + 20.0);
        let py1 = (h - bottom).max(py0 + 20.0);
        let plot_w = px1 - px0;
        let plot_h = py1 - py0;
        let max_val = series
            .iter()
            .flat_map(|s| s.1.iter())
            .map(|v| v.abs())
            .fold(0.0f64, f64::max);
        let y_max = nice_max(max_val);
        let axis = 0xFF8A_96_A6;
        let grid = 0xFFE6_EA_F0;
        let label_color = 0xFF55_606C;
        for i in 0..=4 {
            let t = i as f32 / 4.0;
            let y = py1 - plot_h * t;
            ops.push(DrawOp::Line {
                x1: px0,
                y1: y,
                x2: px1,
                y2: y,
                width: 1.0,
                color: if i == 0 { axis } else { grid },
            });
            let text = format_value(y_max * t as f64);
            let m = SimpleFontMetrics.measure(&text, 10.0);
            ops.push(text_op(text, (px0 - 5.0 - m.w).max(2.0), y - 6.0, 10.0, label_color));
        }
        ops.push(DrawOp::Line { x1: px0, y1: py0, x2: px0, y2: py1, width: 1.0, color: axis });
        // 气泡半径按额外数值列（若存在）归一化。
        let radii: Vec<f64> = if bubble && series.len() == 1 {
            series[0].1.clone()
        } else {
            Vec::new()
        };
        let r_max = radii.iter().cloned().fold(0.0f64, f64::max);
        for (si, (_, values, color)) in series.iter().enumerate() {
            let n = values.len().max(1);
            for (i, &v) in values.iter().enumerate() {
                let x = px0 + plot_w * ((i as f32 + 0.5) / n as f32);
                let frac = ((v.abs() / y_max).clamp(0.0, 1.0)) as f32;
                let y = py1 - plot_h * frac;
                let r = if bubble && r_max > 0.0 {
                    let rv = radii.get(i).copied().unwrap_or(0.0).abs();
                    3.0 + 17.0 * (rv / r_max) as f32
                } else {
                    3.0 + (si as f32).min(2.0)
                };
                ops.push(DrawOp::Circle {
                    cx: x,
                    cy: y,
                    r,
                    fill: Some(0xFF00_0000 | (color & 0x00FF_FFFF)),
                    border: Some((0xFFFF_FFFF, 1.0)),
                });
            }
        }
        let _ = cats;
    }

    /// K 线 / HLOC 图：行数据为 open/high/low/close 四列（或纯数值列）。
    fn build_ohlc(
        &self,
        ops: &mut Vec<DrawOp>,
        w: f32,
        h: f32,
        cats: &[String],
        series: &[(String, Vec<f64>, u32)],
        candlestick: bool,
    ) {
        let top = if self.title.is_empty() { 12.0 } else { 28.0 };
        let left = 42.0f32.min(w * 0.28);
        let right = 12.0f32;
        let bottom = 24.0f32;
        let px0 = left;
        let py0 = top;
        let px1 = (w - right).max(px0 + 20.0);
        let py1 = (h - bottom).max(py0 + 20.0);
        let plot_w = px1 - px0;
        let plot_h = py1 - py0;
        // 解析每行的 (open, high, low, close)。
        let mut ohlc: Vec<(f64, f64, f64, f64)> = Vec::new();
        for row in &self.rows {
            let nums: Vec<f64> = row
                .iter()
                .filter_map(|c| c.trim().parse::<f64>().ok())
                .collect();
            match nums.len() {
                0 => continue,
                1 => {
                    let v = nums[0];
                    ohlc.push((v, v, v, v));
                }
                2 | 3 => {
                    let (lo, hi) = (nums[0].min(nums[1]), nums[0].max(nums[1]));
                    let c = nums.get(2).copied().unwrap_or(nums[1]);
                    ohlc.push((nums[0], hi, lo, c));
                }
                _ => ohlc.push((nums[0], nums[1], nums[2], nums[3])),
            }
        }
        if ohlc.is_empty() {
            for s in series {
                for &v in &s.1 {
                    ohlc.push((v, v, v, v));
                }
            }
        }
        if ohlc.is_empty() {
            ops.push(text_centered_op("No data", w * 0.5, h * 0.5 - 7.0, 12.0, 0xFF88_8888));
            return;
        }
        let lo = ohlc.iter().map(|q| q.2).fold(f64::INFINITY, f64::min);
        let hi = ohlc.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
        let span = (hi - lo).max(1e-9);
        let axis = 0xFF8A_96_A6;
        let grid = 0xFFE6_EA_F0;
        let label_color = 0xFF55_606C;
        for i in 0..=4 {
            let t = i as f32 / 4.0;
            let y = py1 - plot_h * t;
            ops.push(DrawOp::Line {
                x1: px0,
                y1: y,
                x2: px1,
                y2: y,
                width: 1.0,
                color: if i == 0 { axis } else { grid },
            });
            let text = format_value(lo + span * t as f64);
            let m = SimpleFontMetrics.measure(&text, 10.0);
            ops.push(text_op(text, (px0 - 5.0 - m.w).max(2.0), y - 6.0, 10.0, label_color));
        }
        ops.push(DrawOp::Line { x1: px0, y1: py0, x2: px0, y2: py1, width: 1.0, color: axis });
        let n = ohlc.len();
        let slot = plot_w / n as f32;
        let body_w = (slot * 0.6).max(1.0);
        let map_y = |v: f64| -> f32 { py1 - plot_h * (((v - lo) / span).clamp(0.0, 1.0)) as f32 };
        for (i, &(o, hi_v, lo_v, c)) in ohlc.iter().enumerate() {
            let cx = px0 + slot * (i as f32 + 0.5);
            let up = c >= o;
            let color = if up { 0xFF26_A69A } else { 0xFFE2_574C };
            // 高低线。
            ops.push(DrawOp::Line {
                x1: cx,
                y1: map_y(hi_v),
                x2: cx,
                y2: map_y(lo_v),
                width: 1.0,
                color,
            });
            if candlestick {
                let top_y = map_y(o.max(c));
                let bot_y = map_y(o.min(c));
                ops.push(DrawOp::Rect {
                    x: cx - body_w * 0.5,
                    y: top_y,
                    w: body_w,
                    h: (bot_y - top_y).max(1.0),
                    fill: Some(if up { 0xFFFF_FFFF } else { color }),
                    border: Some((color, 1.0)),
                });
            } else {
                // HLOC：左右开收水平刻度线。
                let tick = body_w * 0.5;
                ops.push(DrawOp::Line {
                    x1: cx - tick,
                    y1: map_y(o),
                    x2: cx,
                    y2: map_y(o),
                    width: 1.0,
                    color,
                });
                ops.push(DrawOp::Line {
                    x1: cx,
                    y1: map_y(c),
                    x2: cx + tick,
                    y2: map_y(c),
                    width: 1.0,
                    color,
                });
            }
            if let Some(cat) = cats.get(i) {
                if i % 2 == 0 {
                    ops.push(text_centered_op(cat.clone(), cx, py1 + 5.0, 10.0, label_color));
                }
            }
        }
    }

    fn build_cartesian(
        &self,
        ops: &mut Vec<DrawOp>,
        w: f32,
        h: f32,
        cats: &[String],
        series: &[(String, Vec<f64>, u32)],
        mode: TrueKind,
    ) {
        let top = if self.title.is_empty() { 12.0 } else { 28.0 };
        let left = 42.0f32.min(w * 0.28);
        let right = 10.0f32;
        let bottom = 24.0f32;
        let px0 = left;
        let py0 = top;
        let px1 = (w - right).max(px0 + 20.0);
        let py1 = (h - bottom).max(py0 + 20.0);
        let plot_w = px1 - px0;
        let plot_h = py1 - py0;
        let (y_min, y_max, y_ticks) = self.value_range(series.iter().flat_map(|s| s.1.iter().cloned()));
        let y_span = (y_max - y_min).abs().max(1e-9);
        let grid = 0xFFE6_EA_F0;
        let axis = 0xFF8A_96_A6;
        let label_color = 0xFF55_606C;
        // 网格与 Y 轴刻度（来自 Y 轴配置或自动 nice 区间）
        for (i, &val) in y_ticks.iter().enumerate() {
            let t = ((val - y_min) / y_span) as f32;
            if !(0.0..=1.0).contains(&t) {
                continue;
            }
            let y = py1 - plot_h * t;
            ops.push(DrawOp::Line {
                x1: px0,
                y1: y,
                x2: px1,
                y2: y,
                width: 1.0,
                color: if i == 0 && val <= y_min + 1e-9 { axis } else { grid },
            });
            let text = format_value(val);
            let m = SimpleFontMetrics.measure(&text, 10.0);
            ops.push(text_op(text, (px0 - 5.0 - m.w).max(2.0), y - 6.0, 10.0, label_color));
        }
        // X 轴与分类标签
        ops.push(DrawOp::Line {
            x1: px0,
            y1: py0,
            x2: px0,
            y2: py1,
            width: 1.0,
            color: axis,
        });
        let n = cats.len().max(1);
        let slot = plot_w / n as f32;
        let label_step = ((n as f32 * 46.0) / plot_w.max(1.0)).ceil().max(1.0) as usize;
        let top_labels = matches!(
            self.x_axis.as_ref().map(|a| a.placement),
            Some(AxisPlacement::Top)
        );
        let label_y = if top_labels { py0 - 14.0 } else { py1 + 5.0 };
        // 分类轴标签可被 CategoryAxis.label_function 转换。
        let cat_labels: Vec<String> = match &self.x_axis {
            Some(ax) if ax.label_function.is_some() => cats
                .iter()
                .map(|c| match ax.label_function.as_deref() {
                    Some("upper") => c.to_uppercase(),
                    Some("lower") => c.to_lowercase(),
                    Some(f) if f.starts_with("prefix:") => format!("{}{}", &f[7..], c),
                    _ => c.clone(),
                })
                .collect(),
            _ => cats.to_vec(),
        };
        for (i, cat) in cat_labels.iter().enumerate() {
            let cx = px0 + slot * (i as f32 + 0.5);
            if i % label_step == 0 {
                ops.push(text_centered_op(cat.clone(), cx, label_y, 10.0, label_color));
            }
        }
        if matches!(mode, TrueKind::Line | TrueKind::Area) {
            for (name, values, color) in series {
                let _ = name;
                let pts: Vec<(f32, f32)> = values
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| {
                        let x = px0 + slot * (i as f32 + 0.5);
                        let frac = (((v - y_min) / y_span).clamp(0.0, 1.0)) as f32;
                        (x, py1 - plot_h * frac)
                    })
                    .collect();
                if mode == TrueKind::Area && pts.len() >= 2 {
                    // 面积填充：折线 + 基线闭合多边形。
                    let mut poly = pts.clone();
                    poly.push((pts[pts.len() - 1].0, py1));
                    poly.push((pts[0].0, py1));
                    let fill = 0xFF00_0000 | (*color & 0x00FF_FFFF);
                    ops.push(DrawOp::Polygon { points: poly, color: fill });
                }
                for w in pts.windows(2) {
                    ops.push(DrawOp::Line {
                        x1: w[0].0,
                        y1: w[0].1,
                        x2: w[1].0,
                        y2: w[1].1,
                        width: 2.0,
                        color: *color,
                    });
                }
                if mode == TrueKind::Line {
                    for (x, y) in pts {
                        ops.push(DrawOp::Circle {
                            cx: x,
                            cy: y,
                            r: 3.0,
                            fill: Some(*color),
                            border: Some((0xFFFF_FFFF, 1.0)),
                        });
                    }
                }
            }
        } else {
            let s_count = series.len().max(1);
            let group_w = slot * 0.72;
            let bar_w = (group_w / s_count as f32).max(2.0);
            for (si, (_, values, color)) in series.iter().enumerate() {
                for (i, &v) in values.iter().enumerate() {
                    let frac = (((v - y_min) / y_span).clamp(0.0, 1.0)) as f32;
                    let bh = (plot_h * frac).max(if v.abs() > 0.0 { 1.0 } else { 0.0 });
                    let gx = px0 + slot * i as f32 + (slot - group_w) * 0.5;
                    let x = gx + bar_w * si as f32;
                    let y = py1 - bh;
                    ops.push(DrawOp::Rect {
                        x,
                        y,
                        w: (bar_w - 1.0).max(1.0),
                        h: bh,
                        fill: Some(*color),
                        border: Some((0xFF2A_5A90, 0.8)),
                    });
                }
            }
        }
        // 图例（多个系列时）
        if series.len() > 1 {
            let mut lx = px0;
            let ly = 5.0;
            for (si, (name, _, color)) in series.iter().enumerate() {
                if si >= 4 {
                    break;
                }
                let display = if name.is_empty() { format!("Series {}", si + 1) } else { name.clone() };
                let m = SimpleFontMetrics.measure(&display, 10.0);
                ops.push(DrawOp::Rect {
                    x: lx,
                    y: ly + 2.0,
                    w: 9.0,
                    h: 9.0,
                    fill: Some(*color),
                    border: None,
                });
                ops.push(text_op(display, lx + 12.0, ly, 10.0, 0xFF33_3333));
                lx += 12.0 + m.w + 14.0;
                if lx > w - 40.0 {
                    break;
                }
            }
        }
    }
}

fn nice_max(v: f64) -> f64 {
    if v <= 0.0 || !v.is_finite() {
        return 1.0;
    }
    let mag = 10f64.powf(v.log10().floor());
    let norm = v / mag;
    let step = if norm <= 1.0 {
        1.0
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 5.0 {
        5.0
    } else {
        10.0
    };
    step * mag
}

fn format_value(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else if v.abs() >= 100.0 {
        format!("{:.0}", v)
    } else {
        format!("{:.1}", v)
    }
}

impl Component for Chart {
    fn class_name(&self) -> &'static str { self.class }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.title.clone();
        n.background_color = Some(self.background);
        n.border_style = Some("solid".into());
        n.background_alpha = 1.0;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.title.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(300.0, 200.0)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: f32, h: f32) {
        let ops = self.build_ops(w, h);
        let n = ctx.tree.node_mut(id);
        n.actual = Size::new(w, h);
        n.custom_draw = Some(DrawScene::new(ops));
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

pub struct Legend {
    pub label: String,
}

impl Default for Legend {
    fn default() -> Self { Self { label: "Legend".into() } }
}

impl Component for Legend {
    fn class_name(&self) -> &'static str { "mx.charts.Legend" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.label.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(120.0, 24.0)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(class: &'static str) -> Chart {
        Chart::new(class).with_series("S", vec!["A".into(), "B".into(), "C".into()], vec![10.0, 30.0, 20.0])
    }

    #[test]
    fn chart_styles_from_class_names() {
        assert_eq!(Chart::new("mx.charts.PieChart").style(), ChartStyle::Pie);
        assert_eq!(Chart::new("mx.charts.LineChart").style(), ChartStyle::Line);
        assert_eq!(Chart::new("mx.charts.AreaChart").style(), ChartStyle::Area);
        assert_eq!(Chart::new("mx.charts.ColumnChart").style(), ChartStyle::Column);
        assert_eq!(Chart::new("mx.charts.BarChart").style(), ChartStyle::HorizontalBar);
        assert_eq!(Chart::new("mx.charts.PlotChart").style(), ChartStyle::Scatter);
        assert_eq!(Chart::new("mx.charts.BubbleChart").style(), ChartStyle::Bubble);
        assert_eq!(Chart::new("mx.charts.CandlestickChart").style(), ChartStyle::Candlestick);
        assert_eq!(Chart::new("mx.charts.HLOCChart").style(), ChartStyle::Hloc);
    }

    #[test]
    fn area_chart_fills_polygon_and_draws_line() {
        let c = sample("mx.charts.AreaChart");
        let ops = c.build_ops(300.0, 200.0);
        assert!(ops.iter().any(|o| matches!(o, DrawOp::Polygon { .. })));
        assert!(ops.iter().any(|o| matches!(o, DrawOp::Line { .. })));
    }

    #[test]
    fn bar_chart_draws_horizontal_rects() {
        let c = sample("mx.charts.BarChart");
        let ops = c.build_ops(300.0, 200.0);
        let rects = ops.iter().filter(|o| matches!(o, DrawOp::Rect { .. })).count();
        assert!(rects >= 3);
    }

    #[test]
    fn bubble_and_plot_charts_draw_circles() {
        for class in ["mx.charts.PlotChart", "mx.charts.BubbleChart"] {
            let c = sample(class);
            let ops = c.build_ops(300.0, 200.0);
            assert!(ops.iter().any(|o| matches!(o, DrawOp::Circle { .. })), "{}", class);
        }
    }

    #[test]
    fn candlestick_and_hloc_render_ohlc_rows() {
        let mut c = Chart::new("mx.charts.CandlestickChart");
        c.rows = vec![
            vec!["D1".into(), "10".into(), "15".into(), "8".into(), "12".into()],
            vec!["D2".into(), "12".into(), "14".into(), "9".into(), "10".into()],
        ];
        let ops = c.build_ops(300.0, 200.0);
        assert!(ops.iter().any(|o| matches!(o, DrawOp::Rect { .. })));
        assert!(ops.iter().any(|o| matches!(o, DrawOp::Line { .. })));

        let mut hloc = Chart::new("mx.charts.HLOCChart");
        hloc.rows = c.rows.clone();
        let ops = hloc.build_ops(300.0, 200.0);
        // HLOC 不画实体矩形（除图例外无 Rect）。
        assert!(!ops.iter().any(|o| matches!(o, DrawOp::Rect { .. })));
        assert!(ops.iter().filter(|o| matches!(o, DrawOp::Line { .. })).count() > 5);
    }

    #[test]
    fn chart_uses_configured_y_axis_range_and_ticks() {
        use crate::mx::charts::LinearAxis;
        let c = sample("mx.charts.ColumnChart").with_y_axis(
            LinearAxis::new().with_bounds(0.0, 50.0).base.with_interval(25.0),
        );
        let (mn, mx, ticks) = c.value_range([10.0, 30.0, 20.0].into_iter());
        assert_eq!((mn, mx), (0.0, 50.0));
        assert_eq!(ticks, vec![0.0, 25.0, 50.0]);
        // 柱高按 0..50 映射：30 → 60% 高度。
        let ops = c.build_ops(210.0, 200.0);
        let max_bar = ops
            .iter()
            .filter_map(|o| match o {
                DrawOp::Rect { h, fill: Some(_), .. } if *h > 0.0 => Some(*h),
                _ => None,
            })
            .fold(0.0f32, f32::max);
        // 30/50 × 164 ≈ 98.4。
        assert!(max_bar > 90.0 && max_bar < 105.0, "bar height = {max_bar}");
    }

    #[test]
    fn chart_x_axis_label_function_and_top_placement() {
        use crate::mx::charts::CategoryAxis;
        let mut ca = CategoryAxis::new();
        ca.label_function = Some("upper".to_string());
        ca.base.placement = AxisPlacement::Top;
        let c = sample("mx.charts.LineChart").with_x_axis(ca.base);
        let ops = c.build_ops(300.0, 200.0);
        let labels: Vec<&str> = ops
            .iter()
            .filter_map(|o| match o {
                DrawOp::Text { text, pivot_y, .. } if *pivot_y < 30.0 => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert!(labels.iter().any(|t| *t == "A"), "labels = {:?}", labels);
        assert!(labels.iter().any(|t| *t == "C"));
    }
}
