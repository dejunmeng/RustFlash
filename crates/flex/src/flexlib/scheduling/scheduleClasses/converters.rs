//! flexlib.scheduling.scheduleClasses.utils：日期/像素换算、点线绘制与多选模型。

use std::collections::HashSet;
use std::hash::Hash;

/// 像素位置与日期毫秒值互转（对应 `DatePositionConverter`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DatePositionConverter {
    pub start_date_milliseconds: f64,
    pub total_width: f64,
    pub total_milliseconds: f64,
}

impl DatePositionConverter {
    pub fn new(start_date_milliseconds: f64, total_width: f64, total_milliseconds: f64) -> Self {
        Self { start_date_milliseconds, total_width, total_milliseconds }
    }

    pub fn position_to_milliseconds(&self, position: f64) -> f64 {
        if self.total_width == 0.0 {
            return 0.0;
        }
        position / self.total_width * self.total_milliseconds
    }

    pub fn milliseconds_to_position(&self, milliseconds: f64) -> f64 {
        if self.total_milliseconds == 0.0 {
            return 0.0;
        }
        milliseconds / self.total_milliseconds * self.total_width
    }

    pub fn position_to_milliseconds_absolute(&self, position: f64) -> f64 {
        self.start_date_milliseconds + self.position_to_milliseconds(position)
    }

    pub fn milliseconds_to_position_absolute(&self, milliseconds: f64) -> f64 {
        self.milliseconds_to_position(milliseconds - self.start_date_milliseconds)
    }

    /// 像素位置 → 绝对日期毫秒值（Legacy `positionToDate`）。
    pub fn position_to_date(&self, position: f64) -> f64 {
        self.position_to_milliseconds_absolute(position)
    }

    /// 绝对日期毫秒值 → 像素位置（Legacy `dateToPosition`）。
    pub fn date_to_position(&self, date_ms: f64) -> f64 {
        self.milliseconds_to_position_absolute(date_ms)
    }

    /// Legacy `toString()` 格式。
    pub fn to_string(&self) -> String {
        format!(
            "[object DatePositionConverter startDateMilliseconds:{} totalWidth:{} totalMilliseconds:{}]",
            self.start_date_milliseconds, self.total_width, self.total_milliseconds
        )
    }
}

/// 点线绘制工具：返回线段列表 `(x1, y1, x2, y2)`，对应 `GraphicUtils`。
pub struct GraphicUtils;

impl GraphicUtils {
    /// 水平点线：每 3px 一段，偶数起点落笔、奇数起点抬笔。
    pub fn draw_dotted_horizontal_line(
        y: f64,
        x_start: f64,
        x_end: f64,
    ) -> Vec<(f64, f64, f64, f64)> {
        let mut out = Vec::new();
        let mut x = x_start;
        while x < x_end {
            if (x % 2.0).abs() < f64::EPSILON || ((x as i64) % 2 == 0) {
                out.push((x, y, x + 3.0, y));
            }
            x += 3.0;
        }
        out
    }

    /// Legacy `drawDottedHorizontalLineTo`：偶数起点 `lineTo(x+3, y)`。
    pub fn draw_dotted_horizontal_line_to(y: f64, x_start: f64, x_end: f64) -> Vec<(f64, f64, f64, f64)> {
        Self::draw_dotted_horizontal_line(y, x_start, x_end)
    }
    /// Legacy `drawDottedVerticalLineTo`。
    pub fn draw_dotted_vertical_line_to(x: f64, y_start: f64, y_end: f64) -> Vec<(f64, f64, f64, f64)> {
        Self::draw_dotted_vertical_line(x, y_start, y_end)
    }

    /// 垂直点线：每 3px 一段，偶数起点落笔、奇数起点抬笔。
    pub fn draw_dotted_vertical_line(
        x: f64,
        y_start: f64,
        y_end: f64,
    ) -> Vec<(f64, f64, f64, f64)> {
        let mut out = Vec::new();
        let mut y = y_start;
        while y < y_end {
            if (y % 2.0).abs() < f64::EPSILON || ((y as i64) % 2 == 0) {
                out.push((x, y, x, y + 3.0));
            }
            y += 3.0;
        }
        out
    }
}

/// 调度条目多选模型（对应 `Selection`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection<T: Eq + Hash + Clone> {
    pub allow_multiple_selection: bool,
    selected: Vec<T>,
    index: HashSet<T>,
}

impl<T: Eq + Hash + Clone> Selection<T> {
    pub fn new() -> Self {
        Self { allow_multiple_selection: false, selected: Vec::new(), index: HashSet::new() }
    }

    pub fn has_item(&self, item: &T) -> bool {
        self.index.contains(item)
    }

    pub fn selected_item(&self) -> Option<&T> {
        self.selected.first()
    }

    pub fn set_selected_item(&mut self, item: Option<T>) {
        self.clear();
        if let Some(item) = item {
            self.add_item(item);
        }
    }

    pub fn selected_items(&self) -> &[T] {
        &self.selected
    }

    /// 对应 Legacy `getNumberOfSelectedItems()`。
    pub fn get_number_of_selected_items(&self) -> usize {
        self.selected.len()
    }

    pub fn len(&self) -> usize {
        self.selected.len()
    }

    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    pub fn set_selected_items(&mut self, items: &[T]) {
        self.clear();
        for item in items {
            if self.allow_multiple_selection || self.selected.is_empty() {
                self.push(item.clone());
            } else {
                break;
            }
        }
    }

    pub fn add_item(&mut self, item: T) {
        if !self.allow_multiple_selection {
            self.clear();
        }
        self.push(item);
    }

    pub fn remove_item(&mut self, item: &T) {
        if self.index.remove(item) {
            self.selected.retain(|it| it != item);
        }
    }

    pub fn clear(&mut self) {
        self.selected.clear();
        self.index.clear();
    }

    fn push(&mut self, item: T) {
        if self.index.insert(item.clone()) {
            self.selected.push(item);
        }
    }
}
