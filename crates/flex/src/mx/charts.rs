//! mx.charts.* 的轴与系列描述类型。
//!
//! 对齐 Flex SDK `mx.charts.axis.*` 与 `mx.charts.series.*` 的核心属性：
//! - `AxisBase`：`type`（"numeric"/"category"/"datetime"/"log"）、`title`、
//!   `minimum`/`maximum`、`labelFunction`、`showLabels`、`placement`
//!   （"left"/"right"/"top"/"bottom"）。
//! - `CategoryAxis`：`categoryField`、`dataProvider`、`labelFunction`。
//! - `LinearAxis`：`interval`、`minimum`、`maximum`（默认 NaN 即自动）、
//!   `baseAtZero`（默认 true）。
//! - `LogAxis`：`logBase`（默认 10，必须 > 1）、`interval`。
//! - `DateTimeAxis`：`interval`（默认 1）、`dataUnits`（默认 "days"）、
//!   `labelUnits`、`dateFormat`（默认 "MM/DD/YY"）。
//! - `Series`：`xField`、`yField`、`xField`/`yField`、`displayName`、`dataFunction`、
//!   `labelPosition`、`labelField`；派生 `LineSeries`/`ColumnSeries`/`BarSeries`/
//!   `AreaSeries`/`PieSeries`/`BubbleSeries`（`radiusField`）/`CandlestickSeries`/
//!   `HLOCSeries`（`openField`/`highField`/`lowField`/`closeField`）/`PlotSeries`。
//!
//! 这些类型是非可视对象：作为 `Component` 挂到树上时 `measure` 返回 0×0，
//! 用于在 MXML 中声明图表配置（与图表组件分离存放）。

use crate::core::{BuildCtx, Component, LayoutCtx, NodeId, Px, Size};

/// 轴类型（对应 Flex `mx.charts.chartClasses.AxisBase.type` 常量）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisType {
    Numeric,
    Category,
    DateTime,
    Log,
}

impl AxisType {
    pub fn as_str(self) -> &'static str {
        match self {
            AxisType::Numeric => "numeric",
            AxisType::Category => "category",
            AxisType::DateTime => "datetime",
            AxisType::Log => "log",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "category" => AxisType::Category,
            "datetime" => AxisType::DateTime,
            "log" => AxisType::Log,
            _ => AxisType::Numeric,
        }
    }
}

/// 轴放置位置（对应 `AxisBase.placement` 常用值）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisPlacement {
    Left,
    Right,
    Top,
    Bottom,
}

impl AxisPlacement {
    pub fn as_str(self) -> &'static str {
        match self {
            AxisPlacement::Left => "left",
            AxisPlacement::Right => "right",
            AxisPlacement::Top => "top",
            AxisPlacement::Bottom => "bottom",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "right" => AxisPlacement::Right,
            "top" => AxisPlacement::Top,
            "bottom" => AxisPlacement::Bottom,
            _ => AxisPlacement::Left,
        }
    }
}

/// `mx.charts.chartClasses.AxisBase` 的公共属性。
#[derive(Clone, Debug)]
pub struct AxisBase {
    pub class: &'static str,
    pub axis_type: AxisType,
    pub title: String,
    /// NaN 表示自动。
    pub minimum: f64,
    pub maximum: f64,
    pub interval: f64,
    pub show_labels: bool,
    pub placement: AxisPlacement,
    pub label_function: Option<String>,
    /// `baseAtZero`（LinearAxis 默认 true）。
    pub base_at_zero: bool,
    /// `labelAngle`（默认 0）。
    pub label_angle: f64,
    /// `ticks`：刻度数量（自动计算时用于估算）。
    pub tick_count: usize,
}

impl AxisBase {
    pub fn new(class: &'static str, axis_type: AxisType) -> Self {
        Self {
            class,
            axis_type,
            title: String::new(),
            minimum: f64::NAN,
            maximum: f64::NAN,
            interval: f64::NAN,
            show_labels: true,
            placement: AxisPlacement::Left,
            label_function: None,
            base_at_zero: true,
            label_angle: 0.0,
            tick_count: 0,
        }
    }
    pub fn with_min_max(mut self, min: f64, max: f64) -> Self {
        self.minimum = min;
        self.maximum = max;
        self
    }
    pub fn with_interval(mut self, interval: f64) -> Self {
        self.interval = interval;
        self
    }
    /// 计算 (min, max)：缺省时用 `data_min/data_max`（自动取整到 nice 值）。
    pub fn computed_range(&self, data_min: f64, data_max: f64) -> (f64, f64) {
        let mut min = if self.minimum.is_nan() {
            if self.base_at_zero && data_min > 0.0 {
                0.0
            } else {
                data_min
            }
        } else {
            self.minimum
        };
        let mut max = if self.maximum.is_nan() { data_max } else { self.maximum };
        if self.axis_type == AxisType::Log {
            let base = self.interval.max(2.0);
            min = min.max(1e-9).log(base).floor();
            max = max.max(1e-9).log(base).ceil();
            return (min, max);
        }
        if (max - min).abs() < 1e-12 {
            max = min + 1.0;
        }
        let interval = self.effective_interval(min, max);
        min = (min / interval).floor() * interval;
        max = (max / interval).ceil() * interval;
        (min, max)
    }
    /// 步长：显式 `interval` 或按刻度数自动推导。
    pub fn effective_interval(&self, min: f64, max: f64) -> f64 {
        if !self.interval.is_nan() && self.interval > 0.0 {
            return self.interval;
        }
        let span = (max - min).abs().max(1e-9);
        nice_step(span / 4.0)
    }
    pub fn tick_values(&self, min: f64, max: f64) -> Vec<f64> {
        let interval = self.effective_interval(min, max);
        let mut out = Vec::new();
        let mut v = min;
        let mut guard = 0;
        while v <= max + interval * 1e-6 && guard < 512 {
            out.push(v);
            v += interval;
            guard += 1;
        }
        out
    }
}

fn nice_step(v: f64) -> f64 {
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

/// `mx.charts.CategoryAxis`。
#[derive(Clone, Debug)]
pub struct CategoryAxis {
    pub base: AxisBase,
    pub category_field: String,
    pub data_provider: Vec<String>,
    pub label_function: Option<String>,
}

impl Default for CategoryAxis {
    fn default() -> Self {
        Self::new()
    }
}

impl CategoryAxis {
    pub fn new() -> Self {
        let mut b = AxisBase::new("mx.charts.CategoryAxis", AxisType::Category);
        b.placement = AxisPlacement::Bottom;
        Self {
            base: b,
            category_field: String::new(),
            data_provider: Vec::new(),
            label_function: None,
        }
    }
    pub fn with_categories<I, S>(mut self, cats: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.data_provider = cats.into_iter().map(Into::into).collect();
        self
    }
    /// 分类标签（`labelFunction` 为简单模板函数名：`"upper"`/`"lower"`/`"prefix:x"`）。
    pub fn labels(&self) -> Vec<String> {
        self.data_provider
            .iter()
            .map(|c| match self.label_function.as_deref() {
                Some("upper") => c.to_uppercase(),
                Some("lower") => c.to_lowercase(),
                Some(f) if f.starts_with("prefix:") => format!("{}{}", &f[7..], c),
                _ => c.clone(),
            })
            .collect()
    }
}

/// `mx.charts.LinearAxis`。
#[derive(Clone, Debug)]
pub struct LinearAxis {
    pub base: AxisBase,
}

impl Default for LinearAxis {
    fn default() -> Self {
        Self::new()
    }
}

impl LinearAxis {
    pub fn new() -> Self {
        let b = AxisBase::new("mx.charts.LinearAxis", AxisType::Numeric);
        Self { base: b }
    }
    pub fn with_bounds(mut self, min: f64, max: f64) -> Self {
        self.base.minimum = min;
        self.base.maximum = max;
        self
    }
}

/// `mx.charts.LogAxis`（`logBase` 默认 10）。
#[derive(Clone, Debug)]
pub struct LogAxis {
    pub base: AxisBase,
    /// 对数底（必须 > 1）。
    pub log_base: f64,
}

impl Default for LogAxis {
    fn default() -> Self {
        Self::new()
    }
}

impl LogAxis {
    pub fn new() -> Self {
        let mut b = AxisBase::new("mx.charts.LogAxis", AxisType::Log);
        b.base_at_zero = false;
        Self { base: b, log_base: 10.0 }
    }
    pub fn with_base(mut self, base: f64) -> Self {
        if base > 1.0 {
            self.log_base = base;
            // 同步到 AxisBase.interval 供 computed_range 使用。
            self.base.interval = base;
        }
        self
    }
    /// 把数据值映射到对数刻度。
    pub fn scale(&self, value: f64) -> f64 {
        value.max(1e-9).log(self.log_base)
    }
}

/// `mx.charts.DateTimeAxis`。
#[derive(Clone, Debug)]
pub struct DateTimeAxis {
    pub base: AxisBase,
    /// 间隔单位："milliseconds"/"seconds"/"minutes"/"hours"/"days"/"weeks"/"months"/"years"。
    pub data_units: String,
    pub label_units: String,
    /// 默认 "MM/DD/YY"。
    pub date_format: String,
    pub interval: f64,
}

impl Default for DateTimeAxis {
    fn default() -> Self {
        Self::new()
    }
}

impl DateTimeAxis {
    pub fn new() -> Self {
        let mut b = AxisBase::new("mx.charts.DateTimeAxis", AxisType::DateTime);
        b.base_at_zero = false;
        b.placement = AxisPlacement::Bottom;
        Self {
            base: b,
            data_units: "days".to_string(),
            label_units: "days".to_string(),
            date_format: "MM/DD/YY".to_string(),
            interval: 1.0,
        }
    }
}

/// 系列基类属性（`mx.charts.series.Series`）。
#[derive(Clone, Debug)]
pub struct SeriesBase {
    pub class: &'static str,
    pub x_field: String,
    pub y_field: String,
    pub display_name: String,
    pub label_field: String,
    pub data_function: Option<String>,
    /// `labelPosition`："none"（默认）/"inside"/"outside"。
    pub label_position: String,
    /// 颜色（ARGB）。
    pub fill: Option<u32>,
    pub stroke: Option<u32>,
}

impl SeriesBase {
    pub fn new(class: &'static str) -> Self {
        Self {
            class,
            x_field: String::new(),
            y_field: String::new(),
            display_name: String::new(),
            label_field: String::new(),
            data_function: None,
            label_position: "none".to_string(),
            fill: None,
            stroke: None,
        }
    }
}

macro_rules! simple_series {
    ($name:ident, $class:expr) => {
        #[derive(Clone, Debug)]
        pub struct $name {
            pub base: SeriesBase,
        }
        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }
        impl $name {
            pub fn new() -> Self {
                Self { base: SeriesBase::new($class) }
            }
            pub fn with_fields(mut self, x: impl Into<String>, y: impl Into<String>) -> Self {
                self.base.x_field = x.into();
                self.base.y_field = y.into();
                self
            }
            pub fn with_name(mut self, name: impl Into<String>) -> Self {
                self.base.display_name = name.into();
                self
            }
            pub fn with_color(mut self, argb: u32) -> Self {
                self.base.fill = Some(argb);
                self.base.stroke = Some(argb);
                self
            }
        }
    };
}

simple_series!(AreaSeries, "mx.charts.series.AreaSeries");
simple_series!(BarSeries, "mx.charts.series.BarSeries");
simple_series!(ColumnSeries, "mx.charts.series.ColumnSeries");
simple_series!(LineSeries, "mx.charts.series.LineSeries");
simple_series!(PieSeries, "mx.charts.series.PieSeries");
simple_series!(PlotSeries, "mx.charts.series.PlotSeries");

/// `mx.charts.series.BubbleSeries`：额外 `radiusField`。
#[derive(Clone, Debug)]
pub struct BubbleSeries {
    pub base: SeriesBase,
    pub radius_field: String,
    pub min_radius: Px,
    pub max_radius: Px,
}

impl Default for BubbleSeries {
    fn default() -> Self {
        Self::new()
    }
}

impl BubbleSeries {
    pub fn new() -> Self {
        Self {
            base: SeriesBase::new("mx.charts.series.BubbleSeries"),
            radius_field: String::new(),
            min_radius: 3.0,
            max_radius: 20.0,
        }
    }
    pub fn with_radius_field(mut self, field: impl Into<String>) -> Self {
        self.radius_field = field.into();
        self
    }
}

/// `mx.charts.series.CandlestickSeries` / `HLOCSeries`：OHLC 字段。
#[derive(Clone, Debug)]
pub struct CandlestickSeries {
    pub base: SeriesBase,
    pub open_field: String,
    pub high_field: String,
    pub low_field: String,
    pub close_field: String,
    pub class: &'static str,
}

impl Default for CandlestickSeries {
    fn default() -> Self {
        Self::new()
    }
}

impl CandlestickSeries {
    pub fn new() -> Self {
        Self {
            base: SeriesBase::new("mx.charts.series.CandlestickSeries"),
            open_field: String::new(),
            high_field: String::new(),
            low_field: String::new(),
            close_field: String::new(),
            class: "mx.charts.series.CandlestickSeries",
        }
    }
    /// 构造 HLOC 系列（只画高低线，不画实体）。
    pub fn hloc() -> Self {
        let mut s = Self::new();
        s.class = "mx.charts.series.HLOCSeries";
        s.base.class = "mx.charts.series.HLOCSeries";
        s
    }
    pub fn with_fields(
        mut self,
        open: impl Into<String>,
        high: impl Into<String>,
        low: impl Into<String>,
        close: impl Into<String>,
    ) -> Self {
        self.open_field = open.into();
        self.high_field = high.into();
        self.low_field = low.into();
        self.close_field = close.into();
        self
    }
}

impl Component for AxisComponent {
    fn class_name(&self) -> &'static str {
        self.class
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).explicit = Size::new(0.0, 0.0);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// 非可视轴/系列包装（用于 `register_mx` 与 `create_mx` 的工厂，携带具体配置）。
#[derive(Clone, Debug)]
pub struct AxisComponent {
    pub class: &'static str,
    pub axis: Option<AxisBase>,
    pub series: Option<SeriesBase>,
}

impl AxisComponent {
    pub fn axis(a: AxisBase) -> Self {
        Self { class: a.class, axis: Some(a), series: None }
    }
    pub fn series(s: SeriesBase) -> Self {
        Self { class: s.class, axis: None, series: Some(s) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_axis_range_and_ticks() {
        let a = LinearAxis::new().with_bounds(0.0, 100.0);
        let (min, max) = a.base.computed_range(12.0, 87.0);
        assert_eq!((min, max), (0.0, 100.0));
        let ticks = a.base.tick_values(0.0, 100.0);
        // 自动步长 span/4 = 25 → nice 50？span/4 = 25 → mag=10, norm=2.5 → step=5*10=50? 
        assert!(ticks.len() >= 2);
        assert_eq!(*ticks.first().unwrap(), 0.0);
        assert!(*ticks.last().unwrap() >= 50.0);

        // 自动边界（baseAtZero）。
        let auto = LinearAxis::new();
        let (mn, mx) = auto.base.computed_range(12.0, 87.0);
        assert!(mn <= 0.0);
        assert!(mx >= 87.0);
    }

    #[test]
    fn log_axis_scaling() {
        let mut la = LogAxis::new().with_base(10.0);
        assert!((la.scale(100.0) - 2.0).abs() < 1e-9);
        la.base.interval = 100.0;
        let la2 = LogAxis::new().with_base(2.0);
        assert!((la2.scale(8.0) - 3.0).abs() < 1e-9);
        let (mn, mx) = la2.base.computed_range(1.0, 100.0);
        assert!(mn < mx);
    }

    #[test]
    fn category_and_datetime_defaults() {
        let mut ca = CategoryAxis::new().with_categories(["a", "b"]);
        ca.label_function = Some("upper".to_string());
        assert_eq!(ca.labels(), vec!["A".to_string(), "B".to_string()]);
        assert_eq!(ca.base.placement, AxisPlacement::Bottom);
        let da = DateTimeAxis::new();
        assert_eq!(da.base.axis_type, AxisType::DateTime);
        assert_eq!(da.date_format, "MM/DD/YY");
        assert_eq!(da.interval, 1.0);
    }

    #[test]
    fn series_types_and_defaults() {
        let ls = LineSeries::new().with_fields("x", "y").with_name("Lines");
        assert_eq!(ls.base.class, "mx.charts.series.LineSeries");
        assert_eq!(ls.base.y_field, "y");
        assert_eq!(ls.base.label_position, "none");
        let bb = BubbleSeries::new().with_radius_field("size");
        assert_eq!(bb.radius_field, "size");
        assert_eq!(bb.min_radius, 3.0);
        let cs = CandlestickSeries::hloc();
        assert_eq!(cs.class, "mx.charts.series.HLOCSeries");
    }
}
