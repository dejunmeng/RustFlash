//! flexlib.scheduling.util：时间换算工具（DateUtil）。
//!
//! 同时提供毫秒级常量与日期运算，供时间轴布局、刻度列与调度视图共用。

pub struct DateUtil;

impl DateUtil {
    pub const MINUTE_IN_MILLISECONDS: f64 = 60.0 * 1000.0;
    pub const HOUR_IN_MILLISECONDS: f64 = 60.0 * Self::MINUTE_IN_MILLISECONDS;
    pub const DAY_IN_MILLISECONDS: f64 = 24.0 * Self::HOUR_IN_MILLISECONDS;
    pub const WEEK_IN_MILLISECONDS: f64 = 7.0 * Self::DAY_IN_MILLISECONDS;
    pub const MONTH_IN_MILLISECONDS: f64 = 30.0 * Self::DAY_IN_MILLISECONDS;
    pub const YEAR_IN_MILLISECONDS: f64 = 12.0 * Self::MONTH_IN_MILLISECONDS;
    pub const CENTURY_IN_MILLISECONDS: f64 = 100.0 * Self::YEAR_IN_MILLISECONDS;
    pub const MILLENIUM_IN_MILLISECONDS: f64 = 1000.0 * Self::CENTURY_IN_MILLISECONDS;

    /// 小时 + 分钟 → 自零点起的分钟数。
    pub fn date_to_minutes(hour: f32, minute: f32) -> f32 {
        hour * 60.0 + minute
    }

    /// 分钟数 → "HH:MM"（如 570 → "09:30"）。
    pub fn minutes_to_hour_label(minutes: f32) -> String {
        let total = minutes.round().max(0.0) as i32;
        let h = (total / 60).rem_euclid(24);
        let m = (total % 60).max(0);
        format!("{:02}:{:02}", h, m)
    }

    /// 清除日期时间部分（对齐到 UTC 零点），对应 AS `DateUtil.clearTime`。
    pub fn clear_time(date_ms: f64) -> f64 {
        (date_ms / Self::DAY_IN_MILLISECONDS).floor() * Self::DAY_IN_MILLISECONDS
    }

    /// 复制日期（毫秒值本身不可变，返回同值）。
    pub fn copy_date(date_ms: f64) -> f64 {
        date_ms
    }

    /// 把日期的时间部分设为 `time_ms`（当日毫秒偏移），对应 `DateUtil.setTime`。
    pub fn set_time(date_ms: f64, time_ms: f64) -> f64 {
        Self::clear_time(date_ms) + time_ms.rem_euclid(Self::DAY_IN_MILLISECONDS)
    }

    /// 日期增加毫秒，对应 `DateUtil.addTime`。
    pub fn add_time(date_ms: f64, time_ms: f64) -> f64 {
        date_ms + time_ms
    }

    /// 把当日毫秒偏移拆成 `(hours, minutes, seconds, milliseconds)`，
    /// 对应 Legacy `DateUtil.setTime` 的字段赋值语义（负值按 0 处理）。
    pub fn split_time_offset(time_ms: f64) -> (f64, f64, f64, f64) {
        let t = time_ms.max(0.0);
        (
            (t / Self::HOUR_IN_MILLISECONDS).floor() % 24.0,
            (t / Self::MINUTE_IN_MILLISECONDS).floor() % 60.0,
            (t / 1000.0).floor() % 60.0,
            t.floor() % 1000.0,
        )
    }

    /// 对应 Legacy `setTime`：把日期的时间部分替换为 `time_ms` 偏移
    /// （与现有 `set_time` 等价的显式拆解版本）。
    pub fn set_time_components(date_ms: f64, time_ms: f64) -> f64 {
        Self::clear_time(date_ms) + time_ms.rem_euclid(Self::DAY_IN_MILLISECONDS)
    }

    /// 毫秒差 → 分钟。
    pub fn milliseconds_to_minutes(ms: f64) -> f64 {
        ms / Self::MINUTE_IN_MILLISECONDS
    }

    /// 分钟 → 毫秒。
    pub fn minutes_to_milliseconds(minutes: f64) -> f64 {
        minutes * Self::MINUTE_IN_MILLISECONDS
    }

    /// 按 Flex `DateFormatter` 的 `"L:NNAA"` 格式格式化当日毫秒偏移：
    /// 12 小时制，小时不补零、分钟补零，如 34200000 → `"9:30AM"`。
    /// 负值按 0 处理，超过一天按模 24 小时回绕（与 `minutes_to_hour_label` 的回绕一致）。
    pub fn format_l_nnaa(ms_of_day: f64) -> String {
        let total_minutes = (ms_of_day.max(0.0) / Self::MINUTE_IN_MILLISECONDS)
            .round()
            .rem_euclid(24.0 * 60.0) as i64;
        let hour24 = (total_minutes / 60) as i64;
        let minute = (total_minutes % 60) as i64;
        let (hour12, suffix) = match hour24 {
            0 => (12, "AM"),
            1..=11 => (hour24, "AM"),
            12 => (12, "PM"),
            _ => (hour24 - 12, "PM"),
        };
        format!("{hour12}:{minute:02}{suffix}")
    }
}
