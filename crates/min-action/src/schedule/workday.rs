//! 中国工作日判定：跳过法定节假日，补班的周末照常算工作日。
//!
//! 节假日与调休安排来自 `chinese_holiday`（数据源为国务院公布的通知）。
//! 该库只收录 2004-01-01 到 2026-12-25，区间之外会 panic，也拿不到补班信息，
//! 因此区间外退化为「周一至周五」——宁可少跳过几天，也不让任务因为数据缺失停摆。

use chrono::{Datelike, NaiveDate, Weekday};

use chinese_holiday::{DayKind, Ymd, chinese_holiday};

/// 节假日数据覆盖的第一年。
const COVERAGE_FIRST_YEAR: i32 = 2004;
/// 节假日数据覆盖的最后一年。
const COVERAGE_LAST_YEAR: i32 = 2026;
/// 节假日数据覆盖的最后一个日期（含）。
const COVERAGE_LAST_MONTH: u32 = 12;
/// 同上，最后一个月的第几天。
const COVERAGE_LAST_DAY: u32 = 25;

/// 判断 `date` 是否为需要生成任务的工作日。
///
/// 工作日 = 国务院公布的上班日：周一至周五排除法定节假日，再加上调休补班的周末。
#[must_use]
pub fn is_workday(date: NaiveDate) -> bool {
    match holiday_kind(date) {
        Some(kind) => kind.is_workday(),
        None => matches!(
            date.weekday(),
            Weekday::Mon | Weekday::Tue | Weekday::Wed | Weekday::Thu | Weekday::Fri
        ),
    }
}

/// 查询节假日数据；超出数据覆盖范围时返回 `None`（由调用方按星期回落）。
fn holiday_kind(date: NaiveDate) -> Option<DayKind> {
    let year = date.year();
    if !(COVERAGE_FIRST_YEAR..=COVERAGE_LAST_YEAR).contains(&year) {
        return None;
    }
    if year == COVERAGE_LAST_YEAR
        && (date.month(), date.day()) > (COVERAGE_LAST_MONTH, COVERAGE_LAST_DAY)
    {
        return None;
    }
    let ymd = Ymd::new(
        u16::try_from(year).ok()?,
        u8::try_from(date.month()).ok()?,
        u8::try_from(date.day()).ok()?,
    );
    Some(chinese_holiday(ymd))
}

#[cfg(test)]
mod tests {
    use super::is_workday;
    use chrono::NaiveDate;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("测试用的日期必须合法")
    }

    #[test]
    fn ordinary_weekend_is_not_a_workday() {
        assert!(!is_workday(date(2026, 9, 19)), "2026-09-19 是普通周六");
        assert!(is_workday(date(2026, 9, 21)), "2026-09-21 是普通周一");
    }

    #[test]
    fn statutory_holidays_are_skipped_even_on_weekdays() {
        assert!(!is_workday(date(2026, 10, 1)), "国庆当天是周四，也要跳过");
        assert!(!is_workday(date(2026, 2, 17)), "春节假期要跳过");
    }

    #[test]
    fn makeup_workdays_on_weekends_count_as_workdays() {
        assert!(is_workday(date(2026, 9, 20)), "国庆前的补班周日要照常生成");
        assert!(is_workday(date(2026, 1, 4)), "元旦补班");
    }

    #[test]
    fn dates_outside_the_dataset_fall_back_to_weekdays() {
        assert!(is_workday(date(2027, 1, 1)), "数据范围外按周一至周五判定");
        assert!(!is_workday(date(2027, 1, 2)), "2027-01-02 是周六");
        assert!(
            !is_workday(date(2026, 12, 26)),
            "数据只到 2026-12-25，之后同样按星期判定（周六）"
        );
    }
}
