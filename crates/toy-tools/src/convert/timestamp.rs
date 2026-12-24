//! Unix 时间戳与日期互转。
//!
//! 时间戳按本地时区显示；日期输入按 UTC 解析，与旧版工具行为一致。

use chrono::{Local, NaiveDateTime, TimeZone, Utc};

/// 时间戳（秒或毫秒）→ 本地日期时间字符串。
pub(crate) fn timestamp_to_local(value: i64, unit_ms: bool) -> Option<String> {
    let (secs, nanos) = if unit_ms {
        (
            value.div_euclid(1000),
            (value.rem_euclid(1000) as u32) * 1_000_000,
        )
    } else {
        (value, 0)
    };
    let dt = Utc.timestamp_opt(secs, nanos).single()?;
    Some(
        dt.with_timezone(&Local)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string(),
    )
}

/// `YYYY-MM-DD HH:MM:SS`（按 UTC）→ Unix 秒时间戳。
pub(crate) fn date_to_timestamp(input: &str) -> Option<i64> {
    let naive = NaiveDateTime::parse_from_str(input.trim(), "%Y-%m-%d %H:%M:%S").ok()?;
    Some(Utc.from_utc_datetime(&naive).timestamp())
}

#[cfg(test)]
mod tests {
    use super::{date_to_timestamp, timestamp_to_local};
    use chrono::{Local, TimeZone, Utc};

    #[test]
    fn date_text_is_parsed_as_utc() {
        assert_eq!(
            date_to_timestamp("2023-11-14 22:13:20"),
            Some(1_700_000_000)
        );
        assert_eq!(date_to_timestamp(" 1970-01-01 00:00:00 "), Some(0));
        assert_eq!(date_to_timestamp("2023-11-15"), None);
        assert_eq!(date_to_timestamp("not a date"), None);
    }

    #[test]
    fn seconds_and_milliseconds_show_the_same_local_time() {
        let expected = Utc
            .timestamp_opt(1_700_000_000, 0)
            .single()
            .expect("时间戳有效")
            .with_timezone(&Local)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
        assert_eq!(
            timestamp_to_local(1_700_000_000, false).as_deref(),
            Some(expected.as_str())
        );
        assert_eq!(
            timestamp_to_local(1_700_000_000_000, true).as_deref(),
            Some(expected.as_str())
        );
    }

    #[test]
    fn negative_milliseconds_keep_the_correct_instant() {
        // -1ms 是 1969-12-31 23:59:59.999 UTC，不能向下错成 1970 年的 0.001 秒。
        let expected = Utc
            .timestamp_opt(-1, 999_000_000)
            .single()
            .expect("时间戳有效")
            .with_timezone(&Local)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
        assert_eq!(
            timestamp_to_local(-1, true).as_deref(),
            Some(expected.as_str())
        );
    }
}
