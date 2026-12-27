//! flexlib.scheduling.timelineClasses：时间刻度描述、刻度布局与时间轴渲染。

use crate::core::{Component, LayoutCtx, NodeId, Size};
use crate::flexlib::scheduling::util::DateUtil;

/// 时间刻度描述接口（对应 `ITimeDescriptor`）：`date` 为毫秒值。
pub trait ITimeDescriptor {
    fn get_date(&self) -> f64;
    fn set_date(&mut self, value: f64);
    fn get_description(&self) -> &str;
    fn set_description(&mut self, value: impl Into<String>);
}

/// 时间轴条目渲染器接口（对应 `ITimelineEntryRenderer`，继承
/// `IDataRenderer` 的 `data` 属性）。
pub trait ITimelineEntryRenderer {
    fn set_data(&mut self, descriptor: &SimpleTimeDescriptor);
    fn get_data(&self) -> Option<&SimpleTimeDescriptor>;
}

/// 时间刻度描述（对应 `ITimeDescriptor` / `SimpleTimeDescriptor`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SimpleTimeDescriptor {
    /// 刻度步长（毫秒）。
    pub date: f64,
    /// 显示格式描述（如 "L:NNAA" / "DD/MM/YY"）。
    pub description: String,
}

impl SimpleTimeDescriptor {
    pub fn new(step_milliseconds: f64, description: impl Into<String>) -> Self {
        Self { date: step_milliseconds, description: description.into() }
    }
    pub fn date_milliseconds(&self) -> f64 {
        self.date
    }
    pub fn set_date(&mut self, value: f64) {
        self.date = value;
    }
    pub fn set_description(&mut self, value: impl Into<String>) {
        self.description = value.into();
    }
}

impl ITimeDescriptor for SimpleTimeDescriptor {
    fn get_date(&self) -> f64 {
        self.date
    }
    fn set_date(&mut self, value: f64) {
        self.date = value;
    }
    fn get_description(&self) -> &str {
        &self.description
    }
    fn set_description(&mut self, value: impl Into<String>) {
        self.description = value.into();
    }
}

/// 时间刻度格式工具（对应 `TimeRangeDescriptorUtil`）。
pub struct TimeRangeDescriptorUtil;

impl TimeRangeDescriptorUtil {
    /// 默认时间刻度阶梯：1 分钟到 500 年（与 Legacy 顺序一致）。
    pub fn default_time_range_descriptor() -> Vec<SimpleTimeDescriptor> {
        use DateUtil as D;
        let steps: [(f64, &str); 24] = [
            (D::MINUTE_IN_MILLISECONDS, "L:NNAA"),
            (5.0 * D::MINUTE_IN_MILLISECONDS, "L:NNAA"),
            (10.0 * D::MINUTE_IN_MILLISECONDS, "L:NNAA"),
            (15.0 * D::MINUTE_IN_MILLISECONDS, "L:NNAA"),
            (30.0 * D::MINUTE_IN_MILLISECONDS, "L:NNAA"),
            (60.0 * D::MINUTE_IN_MILLISECONDS, "L:NNAA"),
            (2.0 * D::HOUR_IN_MILLISECONDS, "L:NNAA"),
            (6.0 * D::HOUR_IN_MILLISECONDS, "L:NNAA"),
            (12.0 * D::HOUR_IN_MILLISECONDS, "L:NNAA"),
            (24.0 * D::HOUR_IN_MILLISECONDS, "DD/MM/YY"),
            (2.0 * D::DAY_IN_MILLISECONDS, "DD/MM/YY"),
            (4.0 * D::DAY_IN_MILLISECONDS, "DD/MM/YY"),
            (7.0 * D::DAY_IN_MILLISECONDS, "DD/MM/YY"),
            (14.0 * D::DAY_IN_MILLISECONDS, "DD/MM/YY"),
            (30.0 * D::DAY_IN_MILLISECONDS, "MMM YY"),
            (4.0 * D::MONTH_IN_MILLISECONDS, "MMM YY"),
            (6.0 * D::MONTH_IN_MILLISECONDS, "MMM YY"),
            (9.0 * D::MONTH_IN_MILLISECONDS, "MMM YY"),
            (12.0 * D::MONTH_IN_MILLISECONDS, "MMM YY"),
            (2.0 * D::YEAR_IN_MILLISECONDS, "YYYY"),
            (5.0 * D::YEAR_IN_MILLISECONDS, "YYYY"),
            (10.0 * D::YEAR_IN_MILLISECONDS, "YYYY"),
            (25.0 * D::YEAR_IN_MILLISECONDS, "YYYY"),
            (500.0 * D::YEAR_IN_MILLISECONDS, "YYYY"),
        ];
        Self::convert_array_to_time_range_descriptor(&steps)
    }

    /// Legacy `getDefaultTimeRangeDescriptor` 的别名。
    pub fn get_default_time_range_descriptor() -> Vec<SimpleTimeDescriptor> {
        Self::default_time_range_descriptor()
    }

    pub fn convert_array_to_time_range_descriptor(
        steps: &[(f64, &str)],
    ) -> Vec<SimpleTimeDescriptor> {
        steps
            .iter()
            .map(|(step, desc)| SimpleTimeDescriptor::new(*step, *desc))
            .collect()
    }

    /// 选择在给定内容宽度下不小于 `minimum_width` 的第一档刻度；全部不足时取最粗一档。
    pub fn choose_descriptor(
        ranges: &[SimpleTimeDescriptor],
        total_width: f64,
        total_milliseconds: f64,
        minimum_width: f64,
    ) -> Option<SimpleTimeDescriptor> {
        if ranges.is_empty() {
            return None;
        }
        for entry in ranges {
            let width = if total_milliseconds > 0.0 {
                entry.date / total_milliseconds * total_width
            } else {
                0.0
            };
            if width >= minimum_width {
                return Some(entry.clone());
            }
        }
        ranges.last().cloned()
    }
}

/// 时间轴布局结果项（对应 `TimelineLayoutItem`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimelineLayoutItem {
    pub data: Option<SimpleTimeDescriptor>,
    pub width: f32,
    pub height: f32,
    pub x: f32,
    pub y: f32,
}

/// 时间轴布局（对应 `TimelineLayout`）：按视口与刻度步长生成可见刻度项。
#[derive(Clone, Debug)]
pub struct TimelineLayout {
    pub time_ranges: Vec<SimpleTimeDescriptor>,
    pub minimum_time_range_width: f64,
    pub current_date: f64,
    pub items: Vec<TimelineLayoutItem>,
    pub start_date: f64,
    pub end_date: f64,
    pub content_width: f64,
    pub viewport_width: f64,
    pub viewport_height: f64,
    pub x_position: f64,
}

impl Default for TimelineLayout {
    fn default() -> Self {
        Self::new()
    }
}

impl TimelineLayout {
    pub fn new() -> Self {
        Self {
            time_ranges: TimeRangeDescriptorUtil::default_time_range_descriptor(),
            minimum_time_range_width: 80.0,
            current_date: 0.0,
            items: Vec::new(),
            start_date: 0.0,
            end_date: DateUtil::DAY_IN_MILLISECONDS,
            content_width: 800.0,
            viewport_width: 800.0,
            viewport_height: 30.0,
            x_position: 0.0,
        }
    }

    pub fn with_dates(mut self, start_ms: f64, end_ms: f64) -> Self {
        self.start_date = start_ms;
        self.end_date = end_ms.max(start_ms);
        self
    }

    pub fn total_milliseconds(&self) -> f64 {
        (self.end_date - self.start_date).max(0.0)
    }

    /// 重新计算可见时间刻度项（对应 `TimelineLayout.update`）。
    pub fn update(&mut self) -> &[TimelineLayoutItem] {
        self.calculate_items();
        &self.items
    }

    fn calculate_items(&mut self) {
        let total_ms = self.total_milliseconds();
        if total_ms <= 0.0 || self.content_width <= 0.0 {
            self.items.clear();
            return;
        }
        let descriptor = TimeRangeDescriptorUtil::choose_descriptor(
            &self.time_ranges,
            self.content_width,
            total_ms,
            self.minimum_time_range_width,
        )
        .unwrap_or_else(|| SimpleTimeDescriptor::new(DateUtil::HOUR_IN_MILLISECONDS, "L:NNAA"));
        let step = descriptor.date.max(1.0);
        let count = (total_ms / step).max(1.0);
        let mut column_width = self.content_width / count;
        if column_width < self.minimum_time_range_width {
            column_width = self.minimum_time_range_width;
        }
        self.items.clear();
        let first = (self.x_position / column_width).floor() as i64;
        let last = ((self.x_position + self.viewport_width) / column_width).ceil() as i64;
        let mut i = first;
        while i <= last {
            let ms = i as f64 * step + self.start_date;
            self.current_date = ms;
            self.items.push(TimelineLayoutItem {
                data: Some(SimpleTimeDescriptor::new(step, descriptor.description.clone())),
                width: column_width as f32,
                height: self.viewport_height as f32,
                x: (i as f64 * column_width) as f32,
                y: 0.0,
            });
            i += 1;
        }
    }

    /// 滚动：按像素更新 xPosition 并重新生成可见项。
    pub fn scroll_to(&mut self, x: f64) -> &[TimelineLayoutItem] {
        self.x_position = x.max(0.0);
        self.update()
    }
}

/// 时间轴刻度渲染器（对应 `ITimelineEntryRenderer`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SimpleTimelineEntryRenderer {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub data: Option<SimpleTimeDescriptor>,
    pub label: String,
}

impl SimpleTimelineEntryRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Legacy `.mxml` 的 `set data`：以描述符的 `description` 为格式串格式化 `date`。
    /// Rust 侧 `date` 为当日毫秒偏移：`"L:NNAA"` 走 `DateUtil::format_l_nnaa`，
    /// 其余格式回落到步长标签（`"{:.0}m"` / `"{:.0}d"`）。
    pub fn get_data(&self) -> Option<&SimpleTimeDescriptor> {
        self.data.as_ref()
    }

    pub fn set_data(&mut self, descriptor: &SimpleTimeDescriptor) {
        self.data = Some(descriptor.clone());
        self.label = if descriptor.description == "L:NNAA" {
            DateUtil::format_l_nnaa(descriptor.date)
        } else {
            format_time_label(0.0, descriptor)
        };
    }

    pub fn apply_item(&mut self, item: &TimelineLayoutItem, x_position: f32) {
        self.x = item.x - x_position;
        self.y = item.y;
        self.width = item.width;
        self.height = item.height;
        self.data = item.data.clone();
        self.label = item
            .data
            .as_ref()
            .map(|d| format_time_label(self.y, d))
            .unwrap_or_default();
    }
}

impl ITimelineEntryRenderer for SimpleTimelineEntryRenderer {
    fn set_data(&mut self, descriptor: &SimpleTimeDescriptor) {
        SimpleTimelineEntryRenderer::set_data(self, descriptor);
    }
    fn get_data(&self) -> Option<&SimpleTimeDescriptor> {
        SimpleTimelineEntryRenderer::get_data(self)
    }
}

fn format_time_label(_y: f32, descriptor: &SimpleTimeDescriptor) -> String {
    let total_minutes = (descriptor.date / DateUtil::MINUTE_IN_MILLISECONDS).max(0.0);
    if total_minutes >= 24.0 * 60.0 {
        format!("{:.0}d", descriptor.date / DateUtil::DAY_IN_MILLISECONDS)
    } else {
        format!("{:.0}m", total_minutes)
    }
}

/// 时间轴渲染器（对应 `TimelineViewer`）：把 `TimelineLayout` 的刻度项映射为渲染条目。
#[derive(Clone, Debug, Default)]
pub struct TimelineViewer {
    pub layout: Option<TimelineLayout>,
    pub renderers: Vec<SimpleTimelineEntryRenderer>,
    pub item_renderer: Option<String>,
}

impl TimelineViewer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_item_renderer(&mut self, renderer: impl Into<String>) {
        self.item_renderer = Some(renderer.into());
    }
    pub fn update(&mut self, layout: TimelineLayout) {
        let x_pos = layout.x_position as f32;
        self.renderers = layout
            .items
            .iter()
            .map(|item| {
                let mut r = SimpleTimelineEntryRenderer::new();
                r.apply_item(item, x_pos);
                r
            })
            .collect();
        self.layout = Some(layout);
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

impl Component for TimelineViewer {
    fn class_name(&self) -> &'static str {
        "flexlib.scheduling.timelineClasses.TimelineViewer"
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
}
