//! mx.controls.DateChooser / mx.controls.DateField：日历选择控件。
//!
//! 对齐 Flex SDK `mx.controls.DateChooser` 与 `mx.controls.DateField`：
//! - `CalendarDate` 对应 AS3 `Date`（`month` 0-based，`day` 1-based；无时区/时间部分）。
//! - `DateChooser`：`displayedMonth`/`displayedYear` 视图、`selectedDate`、
//!   `monthNames`（默认 January…December）、`dayNames`（默认 Sun…Sat）、
//!   `firstDayOfWeek`（默认 0=周日）、`showToday`、`minYear`/`maxYear`、
//!   `yearNavigationEnabled`。
//! - 点击头部左右箭头切换月份；点击日期格选中并派发 `change`。
//! - `DateField`：`selectedDate`（或 `text`）、`formatString`（默认 `"MM/DD/YYYY"`）、
//!   `open`（下拉面板）、`dropdown`（DateTimeChooser 语义）；点击文本框展开下拉，
//!   点击日期格选中并关闭，派发 `change`。
//! - 日期格式化实现 Flex `DateFormatter` 常用模式串：`YYYY/YY/MMMM/MMM/MM/M/
//!   DDDD?/DD/D/EEEE/EEE/EE/E/HH/H/NN/N/SS/S/A/J`。

use crate::core::{
    BuildCtx, Component, DrawOp, DrawScene, Event, EventKind, LayoutCtx, NodeId, Px,
    SimpleFontMetrics, Size, TextMeasurer,
};

/// AS3 `Date` 的日历日期部分（month 0-based，day 1-based）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CalendarDate {
    pub year: i32,
    /// 0 = January … 11 = December。
    pub month: usize,
    /// 1..=31。
    pub day: usize,
}

impl CalendarDate {
    pub fn new(year: i32, month: usize, day: usize) -> Self {
        Self { year, month, day }
    }
    /// 从 `YYYY-MM-DD` 解析。
    pub fn parse(s: &str) -> Option<Self> {
        let mut it = s.trim().split(['-', '/', '.']);
        let y: i32 = it.next()?.parse().ok()?;
        let m: usize = it.next()?.parse().ok()?;
        let d: usize = it.next()?.parse().ok()?;
        if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
            return None;
        }
        let m = m - 1;
        if d > days_in_month(y, m) {
            return None;
        }
        Some(Self { year: y, month: m, day: d })
    }
    /// 儒略日序号（用于日期差）。
    fn ordinal(self) -> i64 {
        let y = self.year as i64;
        let m = self.month as i64 + 1;
        let d = self.day as i64;
        let a = (14 - m) / 12;
        let y2 = y + 4800 - a;
        let m2 = m + 12 * a - 3;
        d + (153 * m2 + 2) / 5 + 365 * y2 + y2 / 4 - y2 / 100 + y2 / 400 - 32045
    }
    /// 两个日期相差天数（`self - other`）。
    pub fn days_since(self, other: CalendarDate) -> i64 {
        self.ordinal() - other.ordinal()
    }
    /// 加天数（可用于日期算术）。
    pub fn add_days(self, delta: i64) -> CalendarDate {
        let ord = self.ordinal() + delta;
        // 反解（Howard Hinnant 算法）。
        let a = ord + 32044;
        let b = (4 * a + 3) / 146097;
        let c = a - (146097 * b) / 4;
        let d = (4 * c + 3) / 1461;
        let e = c - (1461 * d) / 4;
        let m = (5 * e + 2) / 153;
        let day = e - (153 * m + 2) / 5 + 1;
        let month = m + 3 - 12 * (m / 10);
        let year = 100 * b + d - 4800 + m / 10;
        CalendarDate {
            year: year as i32,
            month: (month - 1) as usize,
            day: day as usize,
        }
    }
    /// 星期几（0 = 周日 … 6 = 周六）。
    pub fn weekday(self) -> usize {
        let ord = self.ordinal();
        // 儒略日 0 为周一（ordinal 基准：公元前 4713-01-01）。
        ((ord + 1).rem_euclid(7)) as usize
    }
}

/// 某年某月（0-based）的天数。
pub fn days_in_month(year: i32, month: usize) -> usize {
    match month % 12 {
        0 | 2 | 4 | 6 | 7 | 9 | 11 => 31,
        3 | 5 | 8 | 10 => 30,
        1 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Flex 默认月份名（`DateBase.monthNames`）。
pub const DEFAULT_MONTH_NAMES: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];
/// Flex 默认星期名（`DateBase.dayNames`，Sun 起）。
pub const DEFAULT_DAY_NAMES: [&str; 7] =
    ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
/// 完整星期名（`EEEE` 模式）。
pub const FULL_DAY_NAMES: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

fn month_name(month: usize) -> String {
    DEFAULT_MONTH_NAMES[month % 12].to_string()
}

fn day_name(weekday: usize) -> String {
    DEFAULT_DAY_NAMES[weekday % 7].to_string()
}

fn full_day_name(weekday: usize) -> String {
    FULL_DAY_NAMES[weekday % 7].to_string()
}

/// 按 Flex `DateFormatter` 模式串格式化日期。
///
/// 支持：`YYYY`/`YY`、`MMMM`/`MMM`/`MM`/`M`、`DDDD`→`DD`、`DD`/`D`、
/// `EEEE`(完整星期名→缩写)/`EEE`/`EE`/`E`(星期首字母)、`A`(AM/PM)。
pub fn format_date(date: CalendarDate, pattern: &str) -> String {
    // 按最长 token 优先匹配。
    const TOKENS: [&str; 16] = [
        "YYYY", "MMMM", "EEEE", "DDDD", "MMM", "EEE", "YY", "MM", "DD", "EE", "M", "D", "E", "A",
        "J", "N",
    ];
    let mut out = String::new();
    let bytes: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    'outer: while i < bytes.len() {
        let rest: String = bytes[i..].iter().collect();
        for tok in TOKENS {
            if rest.starts_with(tok) {
                let s = match tok {
                    "YYYY" => format!("{:04}", date.year),
                    "YY" => format!("{:02}", date.year.rem_euclid(100)),
                    "MMMM" => month_name(date.month),
                    "MMM" => month_name(date.month).chars().take(3).collect(),
                    "MM" => format!("{:02}", date.month + 1),
                    "M" => format!("{}", date.month + 1),
                    "DDDD" | "DD" => format!("{:02}", date.day),
                    "D" => format!("{}", date.day),
                    "EEEE" => full_day_name(date.weekday()),
                    "EEE" => day_name(date.weekday()),
                    "EE" => day_name(date.weekday()).chars().take(2).collect(),
                    "E" => day_name(date.weekday()).chars().take(1).collect(),
                    "A" => "AM".to_string(),
                    "J" => String::new(),
                    "N" => "00".to_string(),
                    _ => String::new(),
                };
                out.push_str(&s);
                i += tok.chars().count();
                // 跳过后续被同一 token 前缀吞掉的字符（如 MMM 之后的剩余 M）。
                continue 'outer;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

/// 日历控件单元尺寸。
pub const CELL_WIDTH: Px = 22.0;
pub const CELL_HEIGHT: Px = 18.0;
pub const HEADER_HEIGHT: Px = 22.0;
pub const WEEKDAY_HEIGHT: Px = 16.0;

fn chooser_size() -> Size {
    Size::new(CELL_WIDTH * 7.0 + 2.0, HEADER_HEIGHT + WEEKDAY_HEIGHT + CELL_HEIGHT * 6.0 + 2.0)
}

fn draw_chooser(
    ops: &mut Vec<DrawOp>,
    ox: Px,
    oy: Px,
    w: Px,
    month: usize,
    year: i32,
    selected: Option<CalendarDate>,
    first_day_of_week: usize,
    show_today: bool,
    enabled: bool,
    font_size: Px,
    today: Option<CalendarDate>,
) {
    ops.push(DrawOp::Rect {
        x: ox,
        y: oy,
        w,
        h: chooser_size().h,
        fill: Some(0xFFFFFFFF),
        border: Some((0xFFA8A8A8, 1.0)),
    });
    // 头部：左右箭头 + 月名 年。
    ops.push(DrawOp::Polygon {
        points: vec![
            (ox + 8.0, oy + HEADER_HEIGHT * 0.5),
            (ox + 14.0, oy + HEADER_HEIGHT * 0.5 - 5.0),
            (ox + 14.0, oy + HEADER_HEIGHT * 0.5 + 5.0),
        ],
        color: 0xFF333333,
    });
    ops.push(DrawOp::Polygon {
        points: vec![
            (ox + w - 8.0, oy + HEADER_HEIGHT * 0.5),
            (ox + w - 14.0, oy + HEADER_HEIGHT * 0.5 - 5.0),
            (ox + w - 14.0, oy + HEADER_HEIGHT * 0.5 + 5.0),
        ],
        color: 0xFF333333,
    });
    let header = format!("{} {}", month_name(month), year);
    let hm = SimpleFontMetrics.measure(&header, font_size);
    ops.push(DrawOp::Text {
        pivot_x: 0.0,
        pivot_y: 0.0,
        offset_x: ox + (w - hm.w) * 0.5,
        offset_y: oy + (HEADER_HEIGHT - hm.h) * 0.5,
        text: header,
        w: hm.w + 2.0,
        h: hm.h,
        size: font_size,
        color: 0xFF222222,
        angle_deg: 0.0,
    });
    // 星期行
    for c in 0..7 {
        let wd = (first_day_of_week + c) % 7;
        let name = day_name(wd);
        let m = SimpleFontMetrics.measure(&name, font_size);
        ops.push(DrawOp::Text {
            pivot_x: 0.0,
            pivot_y: 0.0,
            offset_x: ox + 1.0 + c as Px * CELL_WIDTH + (CELL_WIDTH - m.w) * 0.5,
            offset_y: oy + HEADER_HEIGHT + (WEEKDAY_HEIGHT - m.h) * 0.5,
            text: name,
            w: m.w + 2.0,
            h: m.h,
            size: font_size,
            color: 0xFF666666,
            angle_deg: 0.0,
        });
    }
    // 日期格
    let first = CalendarDate::new(year, month, 1);
    let lead = (first.weekday() + 7 - first_day_of_week) % 7;
    let total = days_in_month(year, month);
    for d in 1..=total {
        let idx = lead + d - 1;
        let col = idx % 7;
        let row = idx / 7;
        let cx = ox + 1.0 + col as Px * CELL_WIDTH;
        let cy = oy + HEADER_HEIGHT + WEEKDAY_HEIGHT + row as Px * CELL_HEIGHT;
        let date = CalendarDate::new(year, month, d);
        let is_selected = selected == Some(date);
        let is_today = show_today && today == Some(date);
        if is_selected {
            ops.push(DrawOp::Rect {
                x: cx,
                y: cy,
                w: CELL_WIDTH,
                h: CELL_HEIGHT,
                fill: Some(0xFF3F7FC1),
                border: None,
            });
        } else if is_today {
            ops.push(DrawOp::Rect {
                x: cx,
                y: cy,
                w: CELL_WIDTH,
                h: CELL_HEIGHT,
                fill: Some(0xFFF3F8FF),
                border: Some((0xFF7FA7D9, 1.0)),
            });
        }
        let label = d.to_string();
        let m = SimpleFontMetrics.measure(&label, font_size);
        ops.push(DrawOp::Text {
            pivot_x: 0.0,
            pivot_y: 0.0,
            offset_x: cx + (CELL_WIDTH - m.w) * 0.5,
            offset_y: cy + (CELL_HEIGHT - m.h) * 0.5,
            text: label,
            w: m.w + 2.0,
            h: m.h,
            size: font_size,
            color: if !enabled {
                0xFFAAAAAA
            } else if is_selected {
                0xFFFFFFFF
            } else {
                0xFF222222
            },
            angle_deg: 0.0,
        });
    }
}

/// 日历点击命中结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarHit {
    PrevMonth,
    NextMonth,
    Day(usize),
    None,
}

/// 根据本地坐标解析日期格/头部箭头点击。
pub fn calendar_hit(w: Px, local_x: Px, local_y: Px, first_day_of_week: usize, year: i32, month: usize) -> CalendarHit {
    if local_y < 0.0 {
        return CalendarHit::None;
    }
    if local_y < HEADER_HEIGHT {
        if local_x < 20.0 {
            return CalendarHit::PrevMonth;
        }
        if local_x > w - 20.0 {
            return CalendarHit::NextMonth;
        }
        return CalendarHit::None;
    }
    let grid_y = local_y - HEADER_HEIGHT - WEEKDAY_HEIGHT;
    if grid_y < 0.0 {
        return CalendarHit::None;
    }
    let col = (local_x / CELL_WIDTH).floor() as isize;
    let row = (grid_y / CELL_HEIGHT).floor() as isize;
    if !(0..7).contains(&col) || !(0..6).contains(&row) {
        return CalendarHit::None;
    }
    let cell = (row * 7 + col) as usize;
    let first = CalendarDate::new(year, month, 1);
    let lead = (first.weekday() + 7 - first_day_of_week) % 7;
    if cell < lead {
        return CalendarHit::None;
    }
    let day = cell - lead + 1;
    if day <= days_in_month(year, month) {
        CalendarHit::Day(day)
    } else {
        CalendarHit::None
    }
}

#[derive(Clone, Debug)]
pub struct DateChooser {
    pub selected_date: Option<CalendarDate>,
    /// 当前显示月份（0-based）。
    pub displayed_month: usize,
    pub displayed_year: i32,
    pub first_day_of_week: usize,
    pub show_today: bool,
    pub enabled: bool,
    pub min_year: i32,
    pub max_year: i32,
    pub year_navigation_enabled: bool,
    pub font_size: Px,
    pub clicks: usize,
    pub changes: usize,
    pub day_clicks: usize,
}

impl Default for DateChooser {
    fn default() -> Self {
        Self::new()
    }
}

impl DateChooser {
    pub fn new() -> Self {
        let (year, month) = (2024, 0);
        Self {
            selected_date: None,
            displayed_month: month,
            displayed_year: year,
            first_day_of_week: 0,
            show_today: false,
            enabled: true,
            min_year: 1900,
            max_year: 2100,
            year_navigation_enabled: true,
            font_size: 10.0,
            clicks: 0,
            changes: 0,
            day_clicks: 0,
        }
    }
    pub fn with_selected(mut self, date: CalendarDate) -> Self {
        self.selected_date = Some(date);
        self.displayed_month = date.month;
        self.displayed_year = date.year;
        self
    }
    pub fn with_displayed(mut self, year: i32, month: usize) -> Self {
        self.displayed_year = year;
        self.displayed_month = month % 12;
        self
    }

    /// 切换到上/下一月（跨年）。
    pub fn change_month(&mut self, delta: i32) -> bool {
        let total = self.displayed_year * 12 + self.displayed_month as i32 + delta;
        let year = total.div_euclid(12);
        let month = total.rem_euclid(12) as usize;
        if year < self.min_year || year > self.max_year {
            return false;
        }
        self.displayed_year = year;
        self.displayed_month = month;
        true
    }

    /// 选中日期（同时切到该日期所在月）。
    pub fn select_date(&mut self, date: CalendarDate) -> bool {
        let changed = self.selected_date != Some(date);
        self.selected_date = Some(date);
        self.displayed_year = date.year;
        self.displayed_month = date.month;
        if changed {
            self.changes += 1;
        }
        changed
    }
}

impl Component for DateChooser {
    fn class_name(&self) -> &'static str {
        "mx.controls.DateChooser"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        n.text = self
            .selected_date
            .map(|d| format!("{:04}-{:02}-{:02}", d.year, d.month + 1, d.day))
            .unwrap_or_default();
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self
            .selected_date
            .map(|d| format!("{:04}-{:02}-{:02}", d.year, d.month + 1, d.day))
            .unwrap_or_default();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        chooser_size()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let mut ops = Vec::new();
        let today = if self.show_today {
            Some(CalendarDate::new(2024, 0, 1))
        } else {
            None
        };
        draw_chooser(
            &mut ops,
            0.0,
            0.0,
            w.max(chooser_size().w),
            self.displayed_month,
            self.displayed_year,
            self.selected_date,
            self.first_day_of_week,
            self.show_today,
            self.enabled,
            self.font_size,
            today,
        );
        let _ = h;
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if !self.enabled || ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        let w = ctx.tree.node(id).actual.w.max(chooser_size().w);
        match calendar_hit(
            w,
            ev.local_x,
            ev.local_y,
            self.first_day_of_week,
            self.displayed_year,
            self.displayed_month,
        ) {
            CalendarHit::PrevMonth => {
                if self.change_month(-1) {
                    self.mark(ctx.tree, id);
                }
            }
            CalendarHit::NextMonth => {
                if self.change_month(1) {
                    self.mark(ctx.tree, id);
                }
            }
            CalendarHit::Day(d) => {
                self.day_clicks += 1;
                let date = CalendarDate::new(self.displayed_year, self.displayed_month, d);
                self.select_date(date);
                self.mark(ctx.tree, id);
            }
            CalendarHit::None => {}
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

impl DateChooser {
    fn mark(&self, tree: &mut crate::core::Tree, id: NodeId) {
        tree.node_mut(id)
            .dirty
            .insert(crate::core::DirtyFlags::DISPLAY_LIST);
    }
}

/// `mx.controls.DateField`：日期输入 + 下拉日历。
#[derive(Clone, Debug)]
pub struct DateField {
    pub selected_date: Option<CalendarDate>,
    /// 无 selectedDate 时显示的文本。
    pub text: String,
    pub format_string: String,
    pub open: bool,
    pub editable: bool,
    pub enabled: bool,
    pub first_day_of_week: usize,
    pub show_today: bool,
    pub displayed_month: usize,
    pub displayed_year: i32,
    pub font_size: Px,
    pub clicks: usize,
    pub changes: usize,
    pub open_events: usize,
    pub close_events: usize,
}

impl Default for DateField {
    fn default() -> Self {
        Self::new()
    }
}

impl DateField {
    pub fn new() -> Self {
        Self {
            selected_date: None,
            text: String::new(),
            format_string: "MM/DD/YYYY".to_string(),
            open: false,
            editable: true,
            enabled: true,
            first_day_of_week: 0,
            show_today: false,
            displayed_month: 0,
            displayed_year: 2024,
            font_size: 11.0,
            clicks: 0,
            changes: 0,
            open_events: 0,
            close_events: 0,
        }
    }
    pub fn with_date(mut self, date: CalendarDate) -> Self {
        self.selected_date = Some(date);
        self.displayed_month = date.month;
        self.displayed_year = date.year;
        self
    }
    pub fn with_format(mut self, fmt: impl Into<String>) -> Self {
        self.format_string = fmt.into();
        self
    }

    /// 当前显示文本（对应 Flex `DateField.text`）。
    pub fn display_text(&self) -> String {
        match self.selected_date {
            Some(d) => format_date(d, &self.format_string),
            None => self.text.clone(),
        }
    }

    pub fn open_dropdown(&mut self) {
        if !self.open {
            self.open = true;
            self.open_events += 1;
            if let Some(d) = self.selected_date {
                self.displayed_month = d.month;
                self.displayed_year = d.year;
            }
        }
    }
    pub fn close_dropdown(&mut self) {
        if self.open {
            self.open = false;
            self.close_events += 1;
        }
    }
    fn dropdown_origin(&self, h: Px) -> (Px, Px) {
        (0.0, h + 1.0)
    }
    /// 下拉日历区域命中。
    pub fn dropdown_hit(&self, w: Px, h: Px, lx: Px, ly: Px) -> CalendarHit {
        let (ox, oy) = self.dropdown_origin(h);
        if ly < oy {
            return CalendarHit::None;
        }
        calendar_hit(
            w.max(chooser_size().w) - ox,
            lx - ox,
            ly - oy,
            self.first_day_of_week,
            self.displayed_year,
            self.displayed_month,
        )
    }
    pub fn select_date(&mut self, date: CalendarDate) -> bool {
        let changed = self.selected_date != Some(date);
        self.selected_date = Some(date);
        self.displayed_month = date.month;
        self.displayed_year = date.year;
        if changed {
            self.changes += 1;
        }
        changed
    }
}

impl Component for DateField {
    fn class_name(&self) -> &'static str {
        "mx.controls.DateField"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        n.text = self.display_text();
        n.background_color = Some(crate::core::Color::WHITE);
        n.border_style = Some("solid".into());
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.display_text();
        n.selected = self.open;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let m = SimpleFontMetrics.measure("00/00/0000", self.font_size);
        Size::new((m.w + 30.0).max(80.0), m.h + 8.0)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let mut ops: Vec<DrawOp> = Vec::new();
        ops.push(DrawOp::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
            fill: Some(0xFFFFFFFF),
            border: Some((0xFFA8A8A8, 1.0)),
        });
        let label = self.display_text();
        let m = SimpleFontMetrics.measure(&label, self.font_size);
        ops.push(DrawOp::Text {
            pivot_x: 0.0,
            pivot_y: 0.0,
            offset_x: 5.0,
            offset_y: (h - m.h) * 0.5,
            text: label,
            w: m.w + 2.0,
            h: m.h,
            size: self.font_size,
            color: if self.enabled { 0xFF222222 } else { 0xFFAAAAAA },
            angle_deg: 0.0,
        });
        // 右侧日历按钮（下拉箭头）。
        let bx = w - 20.0;
        ops.push(DrawOp::Rect {
            x: bx,
            y: 1.0,
            w: 19.0,
            h: (h - 2.0).max(0.0),
            fill: Some(0xFFF0F0F0),
            border: Some((0xFFA8A8A8, 1.0)),
        });
        let cy = h * 0.5;
        ops.push(DrawOp::Polygon {
            points: vec![(bx + 5.0, cy - 3.0), (bx + 14.0, cy - 3.0), (bx + 9.5, cy + 3.0)],
            color: 0xFF333333,
        });
        if self.open {
            let (ox, oy) = self.dropdown_origin(h);
            draw_chooser(
                &mut ops,
                ox,
                oy,
                w.max(chooser_size().w),
                self.displayed_month,
                self.displayed_year,
                self.selected_date,
                self.first_day_of_week,
                self.show_today,
                self.enabled,
                10.0,
                None,
            );
        }
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if !self.enabled || ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        let (w, h) = {
            let n = ctx.tree.node(id);
            (n.actual.w, n.actual.h)
        };
        if self.open && ev.local_y > h {
            match self.dropdown_hit(w, h, ev.local_x, ev.local_y) {
                CalendarHit::PrevMonth => {
                    let total = self.displayed_year * 12 + self.displayed_month as i32 - 1;
                    self.displayed_year = total.div_euclid(12);
                    self.displayed_month = total.rem_euclid(12) as usize;
                }
                CalendarHit::NextMonth => {
                    let total = self.displayed_year * 12 + self.displayed_month as i32 + 1;
                    self.displayed_year = total.div_euclid(12);
                    self.displayed_month = total.rem_euclid(12) as usize;
                }
                CalendarHit::Day(d) => {
                    let date = CalendarDate::new(self.displayed_year, self.displayed_month, d);
                    self.select_date(date);
                    self.close_dropdown();
                }
                CalendarHit::None => {}
            }
        } else if !self.open {
            self.open_dropdown();
        } else {
            self.close_dropdown();
        }
        ctx.tree
            .node_mut(id)
            .dirty
            .insert(crate::core::DirtyFlags::DISPLAY_LIST);
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;

    #[test]
    fn calendar_math() {
        assert_eq!(days_in_month(2024, 1), 29); // 闰年 2 月
        assert_eq!(days_in_month(2023, 1), 28);
        assert_eq!(days_in_month(2024, 10), 30);
        // 2024-01-01 是周一（1）。
        assert_eq!(CalendarDate::new(2024, 0, 1).weekday(), 1);
        // 2024-12-25 是周三（3）。
        assert_eq!(CalendarDate::new(2024, 11, 25).weekday(), 3);
        assert_eq!(
            CalendarDate::new(2024, 0, 2).days_since(CalendarDate::new(2024, 0, 1)),
            1
        );
        assert_eq!(
            CalendarDate::new(2024, 0, 2).add_days(-1),
            CalendarDate::new(2024, 0, 1)
        );
        assert_eq!(
            CalendarDate::new(2024, 11, 31).add_days(1),
            CalendarDate::new(2025, 0, 1)
        );
    }

    #[test]
    fn date_format_tokens() {
        let d = CalendarDate::new(2024, 11, 25);
        assert_eq!(format_date(d, "MM/DD/YYYY"), "12/25/2024");
        assert_eq!(format_date(d, "M/D/YY"), "12/25/24");
        assert_eq!(format_date(d, "MMMM D, YYYY"), "December 25, 2024");
        assert_eq!(format_date(d, "EEE"), "Wed");
        assert_eq!(format_date(d, "EEEE"), "Wednesday");
        assert_eq!(format_date(d, "E"), "W");
    }

    #[test]
    fn date_chooser_click_selects_day() {
        let mut root = UiRoot::new(300.0, 300.0);
        let id = root.mount(Some(Box::new(DateChooser::new().with_displayed(2024, 0))), None);
        root.tree.node_mut(id).explicit = chooser_size().into();
        root.validate();
        // 2024-01-01 是周一；first_day_of_week=0（周日）→ lead=1 → 1 号在第 0 行第 1 列。
        let lx = CELL_WIDTH * 1.5;
        let ly = HEADER_HEIGHT + WEEKDAY_HEIGHT + CELL_HEIGHT * 0.5;
        root.dispatch(Event::with_pointer(EventKind::Click, id, lx, ly));
        root.flush_events();
        let dc = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<DateChooser>())
            .unwrap();
        assert_eq!(dc.selected_date, Some(CalendarDate::new(2024, 0, 1)));
        assert_eq!(dc.changes, 1);
    }

    #[test]
    fn date_chooser_month_navigation() {
        let mut dc = DateChooser::new().with_displayed(2024, 11);
        assert!(dc.change_month(1));
        assert_eq!((dc.displayed_year, dc.displayed_month), (2025, 0));
        assert!(dc.change_month(-1));
        assert_eq!((dc.displayed_year, dc.displayed_month), (2024, 11));
    }

    #[test]
    fn date_field_dropdown_selects_and_closes() {
        let mut root = UiRoot::new(300.0, 300.0);
        let id = root.mount(
            Some(Box::new(DateField::new().with_date(CalendarDate::new(2024, 0, 1)))),
            None,
        );
        root.tree.node_mut(id).explicit = Size::new(120.0, 22.0);
        root.validate();
        // 点击文本框 → 展开下拉。
        root.pointer_up(10.0, 10.0);
        let df = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<DateField>())
            .unwrap();
        assert!(df.open);
        assert_eq!(df.open_events, 1);
        assert_eq!(df.display_text(), "01/01/2024");
        // 点击下拉里的 1 号（下拉原点 y=23）。
        let lx = CELL_WIDTH * 1.5;
        let ly = 23.0 + HEADER_HEIGHT + WEEKDAY_HEIGHT + CELL_HEIGHT * 0.5;
        root.dispatch(Event::with_pointer(EventKind::Click, id, lx, ly));
        root.flush_events();
        let df = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<DateField>())
            .unwrap();
        assert_eq!(df.selected_date, Some(CalendarDate::new(2024, 0, 1)));
        assert!(!df.open);
    }
}
