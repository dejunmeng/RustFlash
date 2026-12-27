//! Neutral ECMAScript / AVM2 `Date` algorithms for RustFlash.
//!
//! Pure Rust, no external dependencies, standalone testable with
//! `rustc --test src/avm2_date.rs`. The algorithms follow the
//! ECMAScript `Date` specification as specialised by Flash / Ruffle
//! (`core/src/avm2/globals/date.rs`):
//!
//! * Time is an `f64` count of milliseconds since the epoch, clipped
//!   to +/-8.64e15 ms (100,000 years) by [`time_clip`], matching both
//!   ECMAScript `TimeClip` and Flash's limits (the corpus case
//!   `date_set_time_out_of_range`).
//! * Civil-date conversion uses the proleptic Gregorian calendar via
//!   Howard Hinnant's `days_from_civil` / `civil_from_days`.
//! * Field overflow normalises the way `DateAdjustment::calculate` in
//!   Ruffle does: the result is built from the first of the month plus
//!   `(day - 1)` days plus the time of day, so day 31 in February,
//!   hour 25, month 12, etc. roll over instead of failing.
//! * Two-digit years are mapped with `year < 100 => year + 1900`
//!   (Ruffle's `map_year`, applied in the constructor and in
//!   `Date.UTC`), including negative years, which ECMAScript proper
//!   would leave alone.
//! * Local time is never read from the host clock. Every local
//!   operation takes an explicit `tz_offset_minutes`: minutes east of
//!   UTC to add to UTC to obtain local time (UTC+1 is `60`, US Eastern
//!   standard time is `-300`). [`timezone_offset`] returns the Flash
//!   `getTimezoneOffset` convention (UTC minus local, in minutes), so
//!   it is the negation of that parameter.
//! * `Date.parse` is the flexible Flash/Ruffle parser: tokens are
//!   classified in order (slash dates, `HH:MM:SS`, weekday names,
//!   month names, `GMT`/`UTC` offsets, bare numbers), duplicate
//!   year/day/time/timezone tokens fail, a later month name overwrites
//!   an earlier one, bare numbers >= 70 are years (70..=99 gain 1900)
//!   and numbers < 70 are days. See [`parse_date_string`].
//! * Formatting uses the Ruffle/Flash shapes, e.g. `toString` is
//!   `"%a %b %-d %T GMT%z %-Y"` and invalid dates render as
//!   `"Invalid Date"` (except `to_iso_string`, which returns `None`).

/// ECMAScript `TimeClip` bound: +/-8.64e15 ms (100,000 years).
pub const TIME_CLIP_MS: f64 = 8_640_000_000_000_000.0;

/// Milliseconds in one day.
pub const DAY_MS: i64 = 86_400_000;

/// Broken-down calendar fields. `month` is 0-based (January = 0),
/// `date` is 1-based, `day` is 0 = Sunday .. 6 = Saturday.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateParts {
    pub year: i32,
    pub month: u32,
    pub date: u32,
    pub day: u32,
    pub hours: u32,
    pub minutes: u32,
    pub seconds: u32,
    pub milliseconds: u32,
}

// ---------------------------------------------------------------------------
// Civil calendar primitives (Howard Hinnant's algorithms)
// ---------------------------------------------------------------------------

/// Days from 1970-01-01 to `year`-`month`-`date` (`month` 1-based).
fn days_from_civil(year: i128, month: i128, date: i128) -> i128 {
    let year_adj = if month <= 2 { year - 1 } else { year };
    let era = year_adj.div_euclid(400);
    let yoe = year_adj - era * 400; // [0, 399]
    let mp = (month + 9) % 12; // March = 0 .. February = 11
    let doy = (153 * mp + 2) / 5 + date - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of [`days_from_civil`]: returns `(year, month 1-based, date)`.
fn civil_from_days(days: i128) -> (i128, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let date = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    if month <= 2 {
        year += 1;
    }
    (year, month, date)
}

/// Weekday (0 = Sunday) for a day count since the epoch.
/// 1970-01-01 was a Thursday.
fn weekday_from_days(days: i128) -> u32 {
    (days + 4).rem_euclid(7) as u32
}

fn decompose(ms: i64) -> DateParts {
    let days = ms.div_euclid(DAY_MS);
    let tod = ms.rem_euclid(DAY_MS);
    let (year, month, date) = civil_from_days(days as i128);
    DateParts {
        year: year as i32,
        month: month - 1,
        date,
        day: weekday_from_days(days as i128),
        hours: (tod / 3_600_000) as u32,
        minutes: ((tod % 3_600_000) / 60_000) as u32,
        seconds: ((tod % 60_000) / 1_000) as u32,
        milliseconds: (tod % 1_000) as u32,
    }
}

// ---------------------------------------------------------------------------
// ECMAScript MakeTime / MakeDay / MakeDate / TimeClip
// ---------------------------------------------------------------------------

/// `MakeTime`: truncate each field, then combine. `NaN` if any field
/// is non-finite. No clipping (that is [`time_clip`]'s job).
pub fn make_time(hour: f64, minute: f64, second: f64, millisecond: f64) -> f64 {
    if [hour, minute, second, millisecond].iter().any(|v| !v.is_finite()) {
        return f64::NAN;
    }
    ((hour.trunc() * 60.0 + minute.trunc()) * 60.0 + second.trunc()) * 1000.0
        + millisecond.trunc()
}

/// `MakeDay`: `year` / `month` / `date` with month overflow carried
/// into the year and day overflow carried into neighbouring months.
/// `month` is 0-based. `NaN` if any field is non-finite.
pub fn make_day(year: f64, month: f64, date: f64) -> f64 {
    if [year, month, date].iter().any(|v| !v.is_finite()) {
        return f64::NAN;
    }
    let year = year.trunc() as i128;
    let month = month.trunc() as i128;
    let date = date.trunc() as i128;
    let month_rem = month.div_euclid(12);
    let month0 = month.rem_euclid(12);
    let days = days_from_civil(year + month_rem, month0 + 1, 1) + (date - 1);
    days as f64 * DAY_MS as f64
}

/// `MakeDate`: `day + time` in milliseconds, `NaN` if either is `NaN`.
pub fn make_date(day: f64, time: f64) -> f64 {
    if day.is_nan() || time.is_nan() {
        f64::NAN
    } else {
        day + time
    }
}

/// `TimeClip`: `NaN` for non-finite or out-of-range values, otherwise
/// truncated toward zero to an integer number of milliseconds.
/// `-0.0` clips to `0.0`.
pub fn time_clip(ms: f64) -> f64 {
    if !ms.is_finite() || ms.abs() > TIME_CLIP_MS {
        return f64::NAN;
    }
    let truncated = ms.trunc() as i64;
    if truncated == 0 {
        0.0
    } else {
        truncated as f64
    }
}

/// `getTime` / `setTime` on a raw millisecond value.
pub fn get_time(ms: f64) -> f64 {
    time_clip(ms)
}

/// `setTime` on a raw millisecond value.
pub fn set_time(ms: f64) -> f64 {
    time_clip(ms)
}

/// Build a UTC timestamp from civil fields, applying the Flash/Ruffle
/// two-digit-year rule (`year < 100 => year + 1900`). Fields may be
/// fractional or overflowing; they normalise via [`make_day`] and
/// [`make_time`]. The result is clipped.
pub fn utc(
    year: f64,
    month: f64,
    date: f64,
    hour: f64,
    minute: f64,
    second: f64,
    millisecond: f64,
) -> f64 {
    let year = if year.is_finite() && year < 100.0 {
        year + 1900.0
    } else {
        year
    };
    time_clip(make_date(
        make_day(year, month, date),
        make_time(hour, minute, second, millisecond),
    ))
}

/// Integer-field UTC constructor: `month` is 0-based, `date` 1-based.
pub fn make_utc(
    year: i32,
    month: i32,
    date: i32,
    hour: i32,
    minute: i32,
    second: i32,
    millisecond: i32,
) -> f64 {
    utc(
        year as f64,
        month as f64,
        date as f64,
        hour as f64,
        minute as f64,
        second as f64,
        millisecond as f64,
    )
}

/// Build a local timestamp from civil fields (same two-digit-year rule
/// as [`utc`]), subtracting `tz_offset_minutes` (minutes east of UTC).
pub fn make_local(
    year: i32,
    month: i32,
    date: i32,
    hour: i32,
    minute: i32,
    second: i32,
    millisecond: i32,
    tz_offset_minutes: i32,
) -> f64 {
    let as_utc = make_utc(year, month, date, hour, minute, second, millisecond);
    if as_utc.is_nan() {
        return f64::NAN;
    }
    time_clip(as_utc - tz_offset_minutes as f64 * 60_000.0)
}

/// Convert a local timestamp (as if it were UTC milliseconds) to the
/// corresponding UTC millisecond value.
pub fn utc_from_local(local_ms: f64, tz_offset_minutes: i32) -> f64 {
    time_clip(local_ms - tz_offset_minutes as f64 * 60_000.0)
}

/// Convert a UTC millisecond value to the corresponding local
/// timestamp value (the same instant, expressed in local fields).
pub fn local_from_utc(utc_ms: f64, tz_offset_minutes: i32) -> f64 {
    time_clip(utc_ms + tz_offset_minutes as f64 * 60_000.0)
}

// ---------------------------------------------------------------------------
// Components and getters
// ---------------------------------------------------------------------------

/// Break a millisecond value into UTC calendar fields.
/// `None` for invalid (non-finite or out-of-clip) values.
pub fn utc_components(ms: f64) -> Option<DateParts> {
    let clipped = time_clip(ms);
    if clipped.is_nan() {
        return None;
    }
    Some(decompose(clipped as i64))
}

/// Break a millisecond value into local calendar fields for
/// `tz_offset_minutes` (minutes east of UTC). `None` for invalid
/// values.
pub fn local_components(ms: f64, tz_offset_minutes: i32) -> Option<DateParts> {
    let clipped = time_clip(ms);
    if clipped.is_nan() {
        return None;
    }
    let shifted = clipped + tz_offset_minutes as f64 * 60_000.0;
    Some(decompose(shifted.trunc() as i64))
}

fn part_or_nan(parts: Option<DateParts>, pick: impl Fn(DateParts) -> f64) -> f64 {
    parts.map_or(f64::NAN, pick)
}

/// `getUTCFullYear`.
pub fn get_utc_year(ms: f64) -> f64 {
    part_or_nan(utc_components(ms), |p| p.year as f64)
}

/// `getUTCMonth` (0-based).
pub fn get_utc_month(ms: f64) -> f64 {
    part_or_nan(utc_components(ms), |p| p.month as f64)
}

/// `getUTCDate` (1-based day of month).
pub fn get_utc_date(ms: f64) -> f64 {
    part_or_nan(utc_components(ms), |p| p.date as f64)
}

/// `getUTCDay` (0 = Sunday).
pub fn get_utc_day(ms: f64) -> f64 {
    part_or_nan(utc_components(ms), |p| p.day as f64)
}

/// `getUTCHours`.
pub fn get_utc_hours(ms: f64) -> f64 {
    part_or_nan(utc_components(ms), |p| p.hours as f64)
}

/// `getUTCMinutes`.
pub fn get_utc_minutes(ms: f64) -> f64 {
    part_or_nan(utc_components(ms), |p| p.minutes as f64)
}

/// `getUTCSeconds`.
pub fn get_utc_seconds(ms: f64) -> f64 {
    part_or_nan(utc_components(ms), |p| p.seconds as f64)
}

/// `getUTCMilliseconds`.
pub fn get_utc_milliseconds(ms: f64) -> f64 {
    part_or_nan(utc_components(ms), |p| p.milliseconds as f64)
}

/// `getFullYear` in the caller's local timezone.
pub fn get_year(ms: f64, tz_offset_minutes: i32) -> f64 {
    part_or_nan(local_components(ms, tz_offset_minutes), |p| p.year as f64)
}

/// `getMonth` (0-based) in the caller's local timezone.
pub fn get_month(ms: f64, tz_offset_minutes: i32) -> f64 {
    part_or_nan(local_components(ms, tz_offset_minutes), |p| p.month as f64)
}

/// `getDate` (1-based) in the caller's local timezone.
pub fn get_date(ms: f64, tz_offset_minutes: i32) -> f64 {
    part_or_nan(local_components(ms, tz_offset_minutes), |p| p.date as f64)
}

/// `getDay` (0 = Sunday) in the caller's local timezone.
pub fn get_day(ms: f64, tz_offset_minutes: i32) -> f64 {
    part_or_nan(local_components(ms, tz_offset_minutes), |p| p.day as f64)
}

/// `getHours` in the caller's local timezone.
pub fn get_hours(ms: f64, tz_offset_minutes: i32) -> f64 {
    part_or_nan(local_components(ms, tz_offset_minutes), |p| p.hours as f64)
}

/// `getMinutes` in the caller's local timezone.
pub fn get_minutes(ms: f64, tz_offset_minutes: i32) -> f64 {
    part_or_nan(local_components(ms, tz_offset_minutes), |p| p.minutes as f64)
}

/// `getSeconds` in the caller's local timezone.
pub fn get_seconds(ms: f64, tz_offset_minutes: i32) -> f64 {
    part_or_nan(local_components(ms, tz_offset_minutes), |p| p.seconds as f64)
}

/// `getMilliseconds` in the caller's local timezone.
pub fn get_milliseconds(ms: f64, tz_offset_minutes: i32) -> f64 {
    part_or_nan(local_components(ms, tz_offset_minutes), |p| p.milliseconds as f64)
}

/// Flash `getTimezoneOffset`: minutes of UTC minus local time, i.e.
/// the negation of the east-of-UTC `tz_offset_minutes` parameter.
/// `NaN` for invalid dates.
pub fn timezone_offset(ms: f64, tz_offset_minutes: i32) -> f64 {
    if time_clip(ms).is_nan() {
        f64::NAN
    } else {
        -(tz_offset_minutes as f64)
    }
}

// ---------------------------------------------------------------------------
// Setters
// ---------------------------------------------------------------------------

/// Resolve a setter argument: `None` keeps the current component,
/// `Some(finite)` truncates, `Some(non-finite)` invalidates the date.
fn resolve(current: i64, value: Option<f64>) -> Option<i64> {
    match value {
        None => Some(current),
        Some(v) if v.is_finite() => Some(v.trunc() as i64),
        Some(_) => None,
    }
}

fn apply_setter(
    ms: f64,
    tz_offset_minutes: i32,
    is_utc: bool,
    reset_base_on_invalid: bool,
    year: Option<f64>,
    month: Option<f64>,
    date: Option<f64>,
    hour: Option<f64>,
    minute: Option<f64>,
    second: Option<f64>,
    millisecond: Option<f64>,
) -> f64 {
    let base = if is_utc {
        utc_components(ms)
    } else {
        local_components(ms, tz_offset_minutes)
    };
    let base = match base {
        Some(parts) => parts,
        // Ruffle's setFullYear / setUTCFullYear restart from
        // year 0, January 1st, midnight on an invalid date.
        None if reset_base_on_invalid => DateParts {
            year: 0,
            month: 0,
            date: 1,
            day: 6,
            hours: 0,
            minutes: 0,
            seconds: 0,
            milliseconds: 0,
        },
        None => return f64::NAN,
    };
    let y = resolve(base.year as i64, year);
    let mo = resolve(base.month as i64, month);
    let d = resolve(base.date as i64, date);
    let h = resolve(base.hours as i64, hour);
    let mi = resolve(base.minutes as i64, minute);
    let s = resolve(base.seconds as i64, second);
    let ms_part = resolve(base.milliseconds as i64, millisecond);
    let (y, mo, d, h, mi, s, ms_part) = match (y, mo, d, h, mi, s, ms_part) {
        (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(s), Some(ms_part)) => {
            (y, mo, d, h, mi, s, ms_part)
        }
        _ => return f64::NAN,
    };
    let as_utc = time_clip(make_date(
        make_day(y as f64, mo as f64, d as f64),
        make_time(h as f64, mi as f64, s as f64, ms_part as f64),
    ));
    if as_utc.is_nan() {
        return f64::NAN;
    }
    if is_utc {
        as_utc
    } else {
        time_clip(as_utc - tz_offset_minutes as f64 * 60_000.0)
    }
}

/// `setFullYear(year, month?, date?)` in the caller's local timezone.
/// On an invalid date, restarts from year 0, January 1st, midnight.
pub fn set_full_year(
    ms: f64,
    year: f64,
    month: Option<f64>,
    date: Option<f64>,
    tz_offset_minutes: i32,
) -> f64 {
    apply_setter(
        ms,
        tz_offset_minutes,
        false,
        true,
        Some(year),
        month,
        date,
        None,
        None,
        None,
        None,
    )
}

/// `setMonth(month, date?)` in the caller's local timezone.
pub fn set_month(ms: f64, month: f64, date: Option<f64>, tz_offset_minutes: i32) -> f64 {
    apply_setter(
        ms,
        tz_offset_minutes,
        false,
        false,
        None,
        Some(month),
        date,
        None,
        None,
        None,
        None,
    )
}

/// `setDate(date)` in the caller's local timezone.
pub fn set_date(ms: f64, date: f64, tz_offset_minutes: i32) -> f64 {
    apply_setter(
        ms,
        tz_offset_minutes,
        false,
        false,
        None,
        None,
        Some(date),
        None,
        None,
        None,
        None,
    )
}

/// `setHours(hour, minute?, second?, millisecond?)` locally.
pub fn set_hours(
    ms: f64,
    hour: f64,
    minute: Option<f64>,
    second: Option<f64>,
    millisecond: Option<f64>,
    tz_offset_minutes: i32,
) -> f64 {
    apply_setter(
        ms,
        tz_offset_minutes,
        false,
        false,
        None,
        None,
        None,
        Some(hour),
        minute,
        second,
        millisecond,
    )
}

/// `setMinutes(minute, second?, millisecond?)` locally.
pub fn set_minutes(
    ms: f64,
    minute: f64,
    second: Option<f64>,
    millisecond: Option<f64>,
    tz_offset_minutes: i32,
) -> f64 {
    apply_setter(
        ms,
        tz_offset_minutes,
        false,
        false,
        None,
        None,
        None,
        None,
        Some(minute),
        second,
        millisecond,
    )
}

/// `setSeconds(second, millisecond?)` locally.
pub fn set_seconds(
    ms: f64,
    second: f64,
    millisecond: Option<f64>,
    tz_offset_minutes: i32,
) -> f64 {
    apply_setter(
        ms,
        tz_offset_minutes,
        false,
        false,
        None,
        None,
        None,
        None,
        None,
        Some(second),
        millisecond,
    )
}

/// `setMilliseconds(millisecond)` locally.
pub fn set_milliseconds(ms: f64, millisecond: f64, tz_offset_minutes: i32) -> f64 {
    apply_setter(
        ms,
        tz_offset_minutes,
        false,
        false,
        None,
        None,
        None,
        None,
        None,
        None,
        Some(millisecond),
    )
}

/// `setUTCFullYear(year, month?, date?)`. On an invalid date, restarts
/// from year 0, January 1st, midnight UTC.
pub fn set_utc_full_year(
    ms: f64,
    year: f64,
    month: Option<f64>,
    date: Option<f64>,
) -> f64 {
    apply_setter(
        ms,
        0,
        true,
        true,
        Some(year),
        month,
        date,
        None,
        None,
        None,
        None,
    )
}

/// `setUTCMonth(month, date?)`.
pub fn set_utc_month(ms: f64, month: f64, date: Option<f64>) -> f64 {
    apply_setter(
        ms,
        0,
        true,
        false,
        None,
        Some(month),
        date,
        None,
        None,
        None,
        None,
    )
}

/// `setUTCDate(date)`.
pub fn set_utc_date(ms: f64, date: f64) -> f64 {
    apply_setter(
        ms,
        0,
        true,
        false,
        None,
        None,
        Some(date),
        None,
        None,
        None,
        None,
    )
}

/// `setUTCHours(hour, minute?, second?, millisecond?)`.
pub fn set_utc_hours(
    ms: f64,
    hour: f64,
    minute: Option<f64>,
    second: Option<f64>,
    millisecond: Option<f64>,
) -> f64 {
    apply_setter(
        ms,
        0,
        true,
        false,
        None,
        None,
        None,
        Some(hour),
        minute,
        second,
        millisecond,
    )
}

/// `setUTCMinutes(minute, second?, millisecond?)`.
pub fn set_utc_minutes(
    ms: f64,
    minute: f64,
    second: Option<f64>,
    millisecond: Option<f64>,
) -> f64 {
    apply_setter(
        ms,
        0,
        true,
        false,
        None,
        None,
        None,
        None,
        Some(minute),
        second,
        millisecond,
    )
}

/// `setUTCSeconds(second, millisecond?)`.
pub fn set_utc_seconds(ms: f64, second: f64, millisecond: Option<f64>) -> f64 {
    apply_setter(
        ms,
        0,
        true,
        false,
        None,
        None,
        None,
        None,
        None,
        Some(second),
        millisecond,
    )
}

/// `setUTCMilliseconds(millisecond)`.
pub fn set_utc_milliseconds(ms: f64, millisecond: f64) -> f64 {
    apply_setter(
        ms,
        0,
        true,
        false,
        None,
        None,
        None,
        None,
        None,
        None,
        Some(millisecond),
    )
}

// ---------------------------------------------------------------------------
// Date.parse (Flash / Ruffle flexible parser)
// ---------------------------------------------------------------------------

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn month_index(name: &str) -> Option<usize> {
    MONTHS.iter().position(|m| *m == name)
}

/// Parse a slash date: `YYYY/MM/DD`, `MM/DD/YYYY` or `Mon/DD/YYYY`.
/// Returns `(year, month 0-based, date)`.
fn parse_slash_date(token: &str) -> Option<(i64, i64, i64)> {
    let mut parts = token.split('/');
    let first = parts.next()?;
    let parsed = if first.len() == 4 {
        let month = parts.next()?;
        if month.len() != 2 {
            return None;
        }
        let day = parts.next()?;
        if day.len() != 2 {
            return None;
        }
        (
            first.parse::<i64>().ok()?,
            month.parse::<i64>().ok()?.checked_sub(1)?,
            day.parse::<i64>().ok()?,
        )
    } else if first.len() == 2 {
        let day = parts.next()?;
        if day.len() != 2 {
            return None;
        }
        let year = parts.next()?;
        if year.len() != 4 {
            return None;
        }
        (
            year.parse::<i64>().ok()?,
            first.parse::<i64>().ok()?.checked_sub(1)?,
            day.parse::<i64>().ok()?,
        )
    } else if first.len() == 3 {
        let month = month_index(first)? as i64;
        let day = parts.next()?;
        if day.len() != 2 {
            return None;
        }
        let year = parts.next()?;
        if year.len() != 4 {
            return None;
        }
        (year.parse::<i64>().ok()?, month, day.parse::<i64>().ok()?)
    } else {
        return None;
    };
    if parts.next().is_some() {
        return None;
    }
    Some(parsed)
}

/// Parse `HH:MM:SS` (exactly two digits per field).
fn parse_hms(token: &str) -> Option<(i64, i64, i64)> {
    let mut parts = token.split(':');
    let hours = parts.next()?;
    if hours.len() != 2 {
        return None;
    }
    let minutes = parts.next()?;
    if minutes.len() != 2 {
        return None;
    }
    let seconds = parts.next()?;
    if seconds.len() != 2 {
        return None;
    }
    if parts.next().is_some() {
        return None;
    }
    Some((
        hours.parse::<i64>().ok()?,
        minutes.parse::<i64>().ok()?,
        seconds.parse::<i64>().ok()?,
    ))
}

/// Parse a `GMT` / `UTC` token into an offset in minutes east of UTC.
/// Bare `GMT` / `UTC` mean offset 0; the long form is `GMT±HHMM`.
fn parse_gmt_offset(token: &str) -> Option<i32> {
    if token == "GMT" || token == "UTC" {
        return Some(0);
    }
    if token.len() != 8 || !(token.starts_with("GMT") || token.starts_with("UTC")) {
        return None;
    }
    let sign = token.as_bytes()[3];
    let hours: i64 = token[4..6].parse().ok()?;
    let minutes: i64 = token[6..8].parse().ok()?;
    if hours * 3_600 + minutes * 60 >= 86_400 {
        return None;
    }
    let total = hours * 60 + minutes;
    Some(if sign == b'-' {
        -(total as i32)
    } else if sign == b'+' {
        total as i32
    } else {
        return None;
    })
}

/// `Date.parse` with an explicit local timezone offset (minutes east
/// of UTC) used when the string carries no `GMT`/`UTC` token. Returns
/// `NaN` for unparseable input, as `Date.parse` does.
pub fn parse_date_string_with_offset(s: &str, tz_offset_minutes: i32) -> f64 {
    let mut year: Option<i64> = None;
    let mut month: Option<i64> = None;
    let mut day: Option<i64> = None;
    let mut hour: Option<i64> = None;
    let mut minute: Option<i64> = None;
    let mut second: Option<i64> = None;
    let mut zone_offset: Option<i32> = None;

    for token in s.split_ascii_whitespace() {
        if let Some((y, mo, d)) = parse_slash_date(token) {
            if year.is_some() || month.is_some() || day.is_some() {
                return f64::NAN;
            }
            year = Some(y);
            month = Some(mo);
            day = Some(d);
        } else if let Some((h, mi, sec)) = parse_hms(token) {
            if hour.is_some() || minute.is_some() || second.is_some() {
                return f64::NAN;
            }
            hour = Some(h);
            minute = Some(mi);
            second = Some(sec);
        } else if WEEKDAYS.contains(&token) {
            // Weekday names are accepted and ignored.
        } else if let Some(month_index) = month_index(token) {
            // A later month name overwrites an earlier one (Ruffle quirk).
            month = Some(month_index as i64);
        } else if token.starts_with("GMT") || token.starts_with("UTC") {
            if zone_offset.is_some() {
                return f64::NAN;
            }
            zone_offset = Some(match parse_gmt_offset(token) {
                Some(offset) => offset,
                None => return f64::NAN,
            });
        } else if let Ok(num) = token.parse::<u32>() {
            if num >= 70 {
                if year.is_some() {
                    return f64::NAN;
                }
                year = Some(if num < 100 { num as i64 + 1900 } else { num as i64 });
            } else {
                if day.is_some() {
                    return f64::NAN;
                }
                day = Some(num as i64);
            }
        } else {
            return f64::NAN;
        }
    }

    let (year, month, day) = match (year, month, day) {
        (Some(year), Some(month), Some(day)) => (year, month, day),
        _ => return f64::NAN,
    };
    let offset = zone_offset.unwrap_or(tz_offset_minutes);
    let as_utc = make_date(
        make_day(year as f64, month as f64, day as f64),
        make_time(
            hour.unwrap_or(0) as f64,
            minute.unwrap_or(0) as f64,
            second.unwrap_or(0) as f64,
            0.0,
        ),
    );
    if as_utc.is_nan() {
        return f64::NAN;
    }
    time_clip(as_utc - offset as f64 * 60_000.0)
}

/// `Date.parse` assuming UTC when the string carries no `GMT`/`UTC`
/// token (i.e. a caller-side local offset of 0).
pub fn parse_date_string(s: &str) -> f64 {
    parse_date_string_with_offset(s, 0)
}

// ---------------------------------------------------------------------------
// Formatting
// ---------------------------------------------------------------------------

fn gmt_offset_string(tz_offset_minutes: i32) -> String {
    let sign = if tz_offset_minutes < 0 { '-' } else { '+' };
    let abs = tz_offset_minutes.abs();
    format!("{sign}{:02}{:02}", abs / 60, abs % 60)
}

fn format_time(parts: DateParts) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        parts.hours, parts.minutes, parts.seconds
    )
}

fn format_date(parts: DateParts) -> String {
    format!(
        "{} {} {} {}",
        WEEKDAYS[parts.day as usize],
        MONTHS[parts.month as usize],
        parts.date,
        parts.year
    )
}

fn am_pm(hours: u32) -> &'static str {
    if hours < 12 {
        "AM"
    } else {
        "PM"
    }
}

/// `Date.prototype.toString` in the caller's local timezone:
/// `Sat Jun 12 03:00:00 GMT+0000 1999`.
pub fn to_string(ms: f64, tz_offset_minutes: i32) -> String {
    match local_components(ms, tz_offset_minutes) {
        Some(parts) => format!(
            "{} {} {} {} GMT{} {}",
            WEEKDAYS[parts.day as usize],
            MONTHS[parts.month as usize],
            parts.date,
            format_time(parts),
            gmt_offset_string(tz_offset_minutes),
            parts.year
        ),
        None => "Invalid Date".to_string(),
    }
}

/// Alias for [`to_string`].
pub fn date_to_string(ms: f64, tz_offset_minutes: i32) -> String {
    to_string(ms, tz_offset_minutes)
}

/// `Date.prototype.toUTCString`: `Sat Jun 12 03:00:00 1999 UTC`.
pub fn to_utc_string(ms: f64) -> String {
    match utc_components(ms) {
        Some(parts) => format!(
            "{} {} {} {} {} UTC",
            WEEKDAYS[parts.day as usize],
            MONTHS[parts.month as usize],
            parts.date,
            format_time(parts),
            parts.year
        ),
        None => "Invalid Date".to_string(),
    }
}

/// `Date.prototype.toDateString` in the caller's local timezone:
/// `Sat Jun 12 1999`.
pub fn to_date_string(ms: f64, tz_offset_minutes: i32) -> String {
    match local_components(ms, tz_offset_minutes) {
        Some(parts) => format_date(parts),
        None => "Invalid Date".to_string(),
    }
}

/// `Date.prototype.toTimeString` in the caller's local timezone:
/// `03:00:00 GMT+0000`.
pub fn to_time_string(ms: f64, tz_offset_minutes: i32) -> String {
    match local_components(ms, tz_offset_minutes) {
        Some(parts) => format!("{} GMT{}", format_time(parts), gmt_offset_string(tz_offset_minutes)),
        None => "Invalid Date".to_string(),
    }
}

/// `Date.prototype.toLocaleString` in the caller's local timezone:
/// `Sat Jun 12 1999 03:00:00 AM`.
pub fn to_locale_string(ms: f64, tz_offset_minutes: i32) -> String {
    match local_components(ms, tz_offset_minutes) {
        Some(parts) => format!(
            "{} {} {}",
            format_date(parts),
            format_time(parts),
            am_pm(parts.hours)
        ),
        None => "Invalid Date".to_string(),
    }
}

/// `Date.prototype.toLocaleTimeString` in the caller's local timezone:
/// `03:00:00 AM`.
pub fn to_locale_time_string(ms: f64, tz_offset_minutes: i32) -> String {
    match local_components(ms, tz_offset_minutes) {
        Some(parts) => format!("{} {}", format_time(parts), am_pm(parts.hours)),
        None => "Invalid Date".to_string(),
    }
}

fn iso_year(year: i32) -> String {
    if (0..=9999).contains(&year) {
        format!("{year:04}")
    } else if year < 0 {
        format!("-{:-04}", year.abs())
    } else {
        format!("+{year:04}")
    }
}

/// `Date.prototype.toISOString`: `1970-01-01T00:00:00.000Z`.
/// `None` for invalid dates (unlike the other formatters, which
/// return `"Invalid Date"`).
pub fn to_iso_string(ms: f64) -> Option<String> {
    let parts = utc_components(ms)?;
    Some(format!(
        "{}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        iso_year(parts.year),
        parts.month + 1,
        parts.date,
        parts.hours,
        parts.minutes,
        parts.seconds,
        parts.milliseconds
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TS: f64 = 929_156_400_000.0; // 1999-06-12 03:00:00 UTC

    #[test]
    fn epoch_utc_components() {
        assert_eq!(
            utc_components(0.0),
            Some(DateParts {
                year: 1970,
                month: 0,
                date: 1,
                day: 4, // Thursday
                hours: 0,
                minutes: 0,
                seconds: 0,
                milliseconds: 0,
            })
        );
    }

    #[test]
    fn known_timestamp_utc() {
        let parts = utc_components(TS).unwrap();
        assert_eq!((parts.year, parts.month, parts.date, parts.day), (1999, 5, 12, 6));
        assert_eq!((parts.hours, parts.minutes, parts.seconds), (3, 0, 0));
        assert_eq!(get_utc_year(TS), 1999.0);
        assert_eq!(get_utc_month(TS), 5.0);
        assert_eq!(get_utc_day(TS), 6.0);
    }

    #[test]
    fn invalid_components_are_none() {
        assert_eq!(utc_components(f64::NAN), None);
        assert_eq!(utc_components(f64::INFINITY), None);
        assert_eq!(utc_components(TIME_CLIP_MS + 1.0), None);
        assert_eq!(utc_components(-TIME_CLIP_MS - 1.0), None);
        assert!(utc_components(TIME_CLIP_MS).is_some());
        assert!(utc_components(-TIME_CLIP_MS).is_some());
        assert!(get_utc_year(f64::NAN).is_nan());
    }

    #[test]
    fn time_clip_boundaries() {
        assert_eq!(time_clip(8_640_000_000_000_000.0), 8_640_000_000_000_000.0);
        assert!(time_clip(8_640_000_000_000_001.0).is_nan());
        assert_eq!(time_clip(-0.0), 0.0);
        assert_eq!(time_clip(1e-320), 0.0); // subnormal truncates to zero
        assert_eq!(time_clip(1.9), 1.0);
        assert_eq!(time_clip(-1.9), -1.0);
    }

    #[test]
    fn make_time_and_make_day_overflow() {
        assert_eq!(make_time(25.0, 0.0, 0.0, 0.0), 90_000_000.0);
        assert_eq!(make_time(1.0, 30.0, 0.0, 500.0), 5_400_500.0);
        assert!(make_time(f64::NAN, 0.0, 0.0, 0.0).is_nan());
        // Month 12 rolls into next January; day 0 rolls back a day.
        assert_eq!(make_day(2021.0, 12.0, 1.0), make_day(2022.0, 0.0, 1.0));
        assert_eq!(make_day(2021.0, 0.0, 0.0), make_day(2020.0, 11.0, 31.0));
        // Negative months roll backwards.
        assert_eq!(make_day(2021.0, -1.0, 15.0), make_day(2020.0, 11.0, 15.0));
    }

    #[test]
    fn make_utc_two_digit_year() {
        assert_eq!(get_utc_year(make_utc(99, 0, 1, 0, 0, 0, 0)), 1999.0);
        assert_eq!(get_utc_year(make_utc(100, 0, 1, 0, 0, 0, 0)), 100.0);
        assert_eq!(get_utc_year(make_utc(0, 0, 1, 0, 0, 0, 0)), 1900.0);
    }

    #[test]
    fn make_utc_leap_and_day_overflow() {
        // 2020 is a leap year: Feb 31 -> Mar 2.
        assert_eq!(get_utc_month(make_utc(2020, 1, 31, 0, 0, 0, 0)), 2.0);
        assert_eq!(get_utc_date(make_utc(2020, 1, 31, 0, 0, 0, 0)), 2.0);
        // 2021 is not: Feb 31 -> Mar 3.
        assert_eq!(get_utc_date(make_utc(2021, 1, 31, 0, 0, 0, 0)), 3.0);
        assert_eq!(get_utc_date(make_utc(2020, 1, 29, 0, 0, 0, 0)), 29.0);
        // 1900 is not a leap year (divisible by 100, not by 400).
        assert_eq!(get_utc_month(make_utc(1900, 1, 29, 0, 0, 0, 0)), 2.0);
        // 2000 is a leap year.
        assert_eq!(get_utc_month(make_utc(2000, 1, 29, 0, 0, 0, 0)), 1.0);
        // Weekday: 2021-07-29 (month 6) was a Thursday.
        assert_eq!(get_utc_day(make_utc(2021, 6, 29, 4, 22, 55, 11)), 4.0);
    }

    #[test]
    fn local_components_and_timezone_offset() {
        let plus_one = local_components(0.0, 60).unwrap();
        assert_eq!((plus_one.hours, plus_one.date), (1, 1));
        let east = local_components(0.0, -300).unwrap();
        assert_eq!((east.year, east.month, east.date, east.hours), (1969, 11, 31, 19));
        assert_eq!(timezone_offset(0.0, 60), -60.0);
        assert_eq!(timezone_offset(0.0, -300), 300.0);
        assert!(timezone_offset(f64::NAN, 60).is_nan());
    }

    #[test]
    fn local_utc_inverse() {
        assert_eq!(utc_from_local(local_from_utc(TS, 330), 330), TS);
        assert_eq!(local_from_utc(TS, 60), TS + 3_600_000.0);
        let local = make_local(2021, 7, 29, 4, 22, 55, 11, 60);
        assert_eq!(get_year(local, 60), 2021.0);
        assert_eq!(get_hours(local, 60), 4.0);
        // Same instant one hour earlier in UTC.
        assert_eq!(get_utc_hours(local), 3.0);
    }

    #[test]
    fn setters_keep_unspecified_fields() {
        let base = make_utc(2021, 7, 29, 4, 22, 55, 11);
        let moved = set_utc_hours(base, 9.0, None, None, None);
        assert_eq!(get_utc_hours(moved), 9.0);
        assert_eq!(get_utc_minutes(moved), 22.0);
        assert_eq!(get_utc_seconds(moved), 55.0);
        assert_eq!(get_utc_milliseconds(moved), 11.0);
        let moved = set_utc_minutes(base, 8.0, Some(5.0), Some(3.0));
        assert_eq!((get_utc_minutes(moved), get_utc_seconds(moved), get_utc_milliseconds(moved)), (8.0, 5.0, 3.0));
    }

    #[test]
    fn setters_normalise_overflow() {
        let feb = make_utc(2021, 1, 15, 0, 0, 0, 0);
        let moved = set_utc_date(feb, 31.0);
        assert_eq!((get_utc_month(moved), get_utc_date(moved)), (2.0, 3.0));
        let moved = set_utc_month(make_utc(2021, 0, 15, 0, 0, 0, 0), 12.0, None);
        assert_eq!((get_utc_year(moved), get_utc_month(moved)), (2022.0, 0.0));
        let moved = set_utc_hours(make_utc(2021, 0, 15, 0, 0, 0, 0), 25.0, None, None, None);
        assert_eq!((get_utc_date(moved), get_utc_hours(moved)), (16.0, 1.0));
    }

    #[test]
    fn setters_on_invalid_date() {
        // Plain setters keep an invalid date invalid.
        assert!(set_utc_hours(f64::NAN, 9.0, None, None, None).is_nan());
        assert!(set_hours(f64::NAN, 9.0, None, None, None, 60).is_nan());
        // setFullYear restarts from year 0, January 1st, midnight.
        let moved = set_utc_full_year(f64::NAN, 1999.0, None, None);
        assert_eq!(utc_components(moved).unwrap().year, 1999);
        assert_eq!(utc_components(moved).unwrap().month, 0);
        assert_eq!(utc_components(moved).unwrap().date, 1);
        assert_eq!(utc_components(moved).unwrap().hours, 0);
        let moved = set_full_year(f64::NAN, 1999.0, Some(0.0), Some(1.0), 60);
        assert_eq!(get_year(moved, 60), 1999.0);
        assert_eq!(get_hours(moved, 60), 0.0);
    }

    #[test]
    fn setters_nonfinite_argument_is_nan() {
        let base = make_utc(2021, 0, 1, 0, 0, 0, 0);
        assert!(set_utc_hours(base, f64::NAN, None, None, None).is_nan());
        assert!(set_utc_seconds(base, 1.0, Some(f64::INFINITY)).is_nan());
        // Explicit undefined (None) keeps the current field instead.
        assert!(!set_utc_seconds(base, 1.0, None).is_nan());
    }

    #[test]
    fn parse_gmt_offsets() {
        assert_eq!(
            parse_date_string("Wed Apr 12 15:30:17 2006 GMT-0700"),
            parse_date_string_with_offset("Wed Apr 12 15:30:17 2006 GMT-0700", 0)
        );
        let minus_seven = parse_date_string("Wed Apr 12 15:30:17 2006 GMT-0700");
        assert_eq!(get_utc_hours(minus_seven), 22.0);
        assert_eq!(get_utc_minutes(minus_seven), 30.0);
        assert_eq!(get_utc_date(minus_seven), 12.0);
        assert_eq!(get_utc_hours(parse_date_string("Wed Apr 12 15:30:17 2006 GMT+0700")), 8.0);
        assert_eq!(get_utc_hours(parse_date_string("Wed Apr 12 15:30:17 2006 GMT-0200")), 17.0);
    }

    #[test]
    fn parse_plain_and_two_digit_year() {
        let parsed = parse_date_string("Sat Apr 30 1974");
        assert_eq!((get_utc_year(parsed), get_utc_month(parsed), get_utc_date(parsed)), (1974.0, 3.0, 30.0));
        assert_eq!(get_utc_year(parse_date_string("Sat Apr 30 77")), 1977.0);
        // Bare local dates honour the caller offset.
        assert_eq!(get_hours(parse_date_string_with_offset("Sat Apr 30 1974", 60), 60), 0.0);
        assert_eq!(get_utc_hours(parse_date_string_with_offset("Sat Apr 30 1974", 60)), 23.0);
    }

    #[test]
    fn parse_slash_formats() {
        assert_eq!(get_utc_year(parse_date_string("1988/04/03")), 1988.0);
        assert_eq!(get_utc_date(parse_date_string("04/03/1988")), 3.0);
        assert_eq!(get_utc_month(parse_date_string("Apr/03/1988")), 3.0);
        let parsed = parse_date_string("Apr/03/1988 15:30:17");
        assert_eq!((get_utc_hours(parsed), get_utc_minutes(parsed), get_utc_seconds(parsed)), (15.0, 30.0, 17.0));
        // Order of tokens does not matter.
        assert_eq!(
            parse_date_string("15:30:17    Apr/03/1988   "),
            parse_date_string("Apr/03/1988 15:30:17")
        );
    }

    #[test]
    fn parse_invalid_inputs() {
        assert!(parse_date_string("Wed Apr 12 15:30:17 GMT-0700").is_nan()); // no year
        assert!(parse_date_string("Wed 12 15:30:17 GMT-0700 2006").is_nan()); // no month
        assert!(parse_date_string("Sat Jan 30").is_nan()); // no year
        assert!(parse_date_string("Sat Jan 70 77").is_nan()); // both numbers are years
        assert!(parse_date_string("Sat Jan 30 random 77").is_nan());
        assert!(parse_date_string("Sat Jan 30 77 Apr/03/1988").is_nan()); // duplicate date
        assert!(parse_date_string("Sat Jan 30 77 GMT-0700 GMT-0800").is_nan()); // duplicate zone
        assert!(parse_date_string("12").is_nan());
        assert!(parse_date_string("").is_nan());
    }

    #[test]
    fn parse_month_overwrite_quirk() {
        // A later month name replaces an earlier one (Ruffle corpus).
        let parsed = parse_date_string("Sat Jan Oct 30 77");
        assert_eq!((get_utc_year(parsed), get_utc_month(parsed), get_utc_date(parsed)), (1977.0, 9.0, 30.0));
        let parsed = parse_date_string("1999 Mon Sun Sat Apr 30");
        assert_eq!(get_utc_month(parsed), 3.0);
    }

    #[test]
    fn formatting_utc() {
        assert_eq!(to_utc_string(TS), "Sat Jun 12 03:00:00 1999 UTC");
        assert_eq!(to_utc_string(0.0), "Thu Jan 1 00:00:00 1970 UTC");
        assert_eq!(to_iso_string(TS).unwrap(), "1999-06-12T03:00:00.000Z");
        assert_eq!(to_iso_string(0.0).unwrap(), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            to_iso_string(make_utc(99, 0, 1, 0, 0, 0, 0)).unwrap(),
            "1999-01-01T00:00:00.000Z"
        );
    }

    #[test]
    fn formatting_local() {
        assert_eq!(to_string(TS, 60), "Sat Jun 12 04:00:00 GMT+0100 1999");
        assert_eq!(date_to_string(TS, -300), "Fri Jun 11 22:00:00 GMT-0500 1999");
        assert_eq!(to_date_string(TS, 60), "Sat Jun 12 1999");
        assert_eq!(to_time_string(TS, 60), "04:00:00 GMT+0100");
        assert_eq!(to_locale_string(TS, 60), "Sat Jun 12 1999 04:00:00 AM");
        assert_eq!(to_locale_string(TS, -300), "Fri Jun 11 1999 22:00:00 PM");
        assert_eq!(to_locale_time_string(TS, 60), "04:00:00 AM");
    }

    #[test]
    fn formatting_invalid_date() {
        assert_eq!(to_string(f64::NAN, 0), "Invalid Date");
        assert_eq!(to_utc_string(f64::NAN), "Invalid Date");
        assert_eq!(to_date_string(f64::NAN, 0), "Invalid Date");
        assert_eq!(to_time_string(f64::NAN, 0), "Invalid Date");
        assert_eq!(to_locale_string(f64::NAN, 0), "Invalid Date");
        assert_eq!(to_iso_string(f64::NAN), None);
    }

    #[test]
    fn set_time_clip_and_get_time() {
        assert_eq!(set_time(8_640_000_000_000_000.0), 8_640_000_000_000_000.0);
        assert!(set_time(8_640_000_000_000_001.0).is_nan());
        assert_eq!(get_time(-0.0), 0.0);
    }
}
