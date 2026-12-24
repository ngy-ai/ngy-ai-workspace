//! 时间戳（钉钉本地库里的毫秒时间）的本地化展示格式。

use chrono::{DateTime, Datelike, Days, Local, Timelike};

/// 把毫秒时间戳转成本地时间；无效值返回 `None`。
pub fn to_local(ms: i64) -> Option<DateTime<Local>> {
    if ms <= 0 {
        return None;
    }
    DateTime::from_timestamp_millis(ms).map(|dt| dt.with_timezone(&Local))
}

/// 判断毫秒时间戳是否落在 `now` 当天起往前 `days` 个本地自然日内（含今天）。
pub fn within_recent_days(ms: i64, now: &DateTime<Local>, days: u64) -> bool {
    if days == 0 {
        return false;
    }
    let Some(dt) = to_local(ms) else {
        return false;
    };
    let today = now.date_naive();
    let date = dt.date_naive();
    let Some(earliest) = today.checked_sub_days(Days::new(days - 1)) else {
        return false;
    };
    date <= today && date >= earliest
}

/// 列表里的紧凑时间：今天 `HH:MM`，昨天 `昨天`，今年内 `MM-DD`，跨年 `YYYY-MM-DD`。
pub fn short_time(ms: i64, now: &DateTime<Local>) -> String {
    let Some(dt) = to_local(ms) else {
        return String::new();
    };
    let today = now.date_naive();
    let date = dt.date_naive();
    if date == today {
        format!("{:02}:{:02}", dt.hour(), dt.minute())
    } else if Some(date) == today.pred_opt() {
        "昨天".to_string()
    } else if dt.year() == now.year() {
        format!("{:02}-{:02}", dt.month(), dt.day())
    } else {
        format!("{}-{:02}-{:02}", dt.year(), dt.month(), dt.day())
    }
}

/// 详情里的时间：今天 `HH:MM`，今年内 `MM-DD HH:MM`，跨年 `YYYY-MM-DD HH:MM`。
pub fn full_time(ms: i64, now: &DateTime<Local>) -> String {
    let Some(dt) = to_local(ms) else {
        return String::new();
    };
    let today = now.date_naive();
    let date = dt.date_naive();
    if date == today {
        format!("今天 {:02}:{:02}", dt.hour(), dt.minute())
    } else if Some(date) == today.pred_opt() {
        format!("昨天 {:02}:{:02}", dt.hour(), dt.minute())
    } else if dt.year() == now.year() {
        format!(
            "{:02}-{:02} {:02}:{:02}",
            dt.month(),
            dt.day(),
            dt.hour(),
            dt.minute()
        )
    } else {
        format!(
            "{}-{:02}-{:02} {:02}:{:02}",
            dt.year(),
            dt.month(),
            dt.day(),
            dt.hour(),
            dt.minute()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn local(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
    }

    #[test]
    fn short_time_formats_by_recency() {
        let now = local(2026, 12, 21, 10, 30);
        assert_eq!(
            short_time(local(2026, 12, 21, 9, 5).timestamp_millis(), &now),
            "09:05"
        );
        assert_eq!(
            short_time(local(2026, 12, 20, 23, 59).timestamp_millis(), &now),
            "昨天"
        );
        assert_eq!(
            short_time(local(2026, 12, 18, 16, 40).timestamp_millis(), &now),
            "12-18"
        );
        assert_eq!(
            short_time(local(2025, 7, 10, 8, 0).timestamp_millis(), &now),
            "2025-07-10"
        );
        assert_eq!(short_time(0, &now), "");
    }

    #[test]
    fn within_recent_days_uses_local_calendar_days() {
        let now = local(2026, 12, 21, 10, 30);
        let ts = |y, m, d| local(y, m, d, 12, 0).timestamp_millis();
        assert!(within_recent_days(ts(2026, 12, 21), &now, 1));
        assert!(!within_recent_days(ts(2026, 12, 20), &now, 1));
        assert!(within_recent_days(ts(2026, 12, 19), &now, 3));
        assert!(!within_recent_days(ts(2026, 12, 18), &now, 3));
        assert!(!within_recent_days(0, &now, 3));
    }

    #[test]
    fn full_time_formats_by_recency() {
        let now = local(2026, 12, 21, 10, 30);
        assert_eq!(
            full_time(local(2026, 12, 21, 9, 5).timestamp_millis(), &now),
            "今天 09:05"
        );
        assert_eq!(
            full_time(local(2026, 12, 20, 23, 59).timestamp_millis(), &now),
            "昨天 23:59"
        );
        assert_eq!(
            full_time(local(2026, 12, 18, 16, 40).timestamp_millis(), &now),
            "12-18 16:40"
        );
        assert_eq!(
            full_time(local(2025, 7, 10, 8, 0).timestamp_millis(), &now),
            "2025-07-10 08:00"
        );
    }
}
