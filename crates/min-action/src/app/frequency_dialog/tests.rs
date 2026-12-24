//! 频率对话框解析逻辑无头验收（T014）。
//!
//! 对话框的核心是 `resolve_frequency`：把用户选择的种类、输入框文本与勾选的星期
//! 解析成 `Frequency`，并对非法数值给出可读错误。这里直接验证该纯函数，无需 GPU。

use super::FrequencyKind;
use super::resolve_frequency;
use crate::model::{Frequency, Weekdays};

/// 周一、周三的位图。
const MON_WED: u8 = 0b0000_0101;

fn mon_wed() -> Weekdays {
    Weekdays::from_mask(MON_WED).expect("周一、周三")
}

#[test]
fn daily_needs_no_value() {
    assert_eq!(
        resolve_frequency(FrequencyKind::Daily, "", mon_wed()),
        Ok(Frequency::Daily)
    );
    assert_eq!(
        resolve_frequency(FrequencyKind::Daily, "随便填", mon_wed()),
        Ok(Frequency::Daily),
        "每天模式忽略数值输入"
    );
}

#[test]
fn workdays_needs_no_value() {
    assert_eq!(
        resolve_frequency(FrequencyKind::Workdays, "", mon_wed()),
        Ok(Frequency::Workdays),
        "工作日由节假日日历决定，不需要额外参数"
    );
    assert_eq!(
        resolve_frequency(FrequencyKind::Workdays, "5", mon_wed()),
        Ok(Frequency::Workdays),
        "工作日模式忽略数值输入"
    );
}

#[test]
fn every_n_days_parses_valid_range() {
    assert_eq!(
        resolve_frequency(FrequencyKind::EveryNDays, "3", mon_wed()),
        Ok(Frequency::EveryNDays(3))
    );
}

#[test]
fn every_n_days_rejects_out_of_range() {
    assert!(resolve_frequency(FrequencyKind::EveryNDays, "0", mon_wed()).is_err());
    assert!(resolve_frequency(FrequencyKind::EveryNDays, "366", mon_wed()).is_err());
    assert!(resolve_frequency(FrequencyKind::EveryNDays, "abc", mon_wed()).is_err());
}

#[test]
fn weekly_days_uses_the_ticked_days() {
    assert_eq!(
        resolve_frequency(FrequencyKind::WeeklyDays, "", mon_wed()),
        Ok(Frequency::WeeklyDays(mon_wed())),
        "勾选的星期就是频率本身，与数值输入无关"
    );
}

#[test]
fn kind_inferred_from_current_frequency() {
    use super::FrequencyKind::*;
    assert_eq!(FrequencyKind::from_frequency(Frequency::Daily), Daily);
    assert_eq!(FrequencyKind::from_frequency(Frequency::Workdays), Workdays);
    assert_eq!(
        FrequencyKind::from_frequency(Frequency::EveryNDays(4)),
        EveryNDays
    );
    assert_eq!(
        FrequencyKind::from_frequency(Frequency::WeeklyDays(mon_wed())),
        WeeklyDays
    );
}

#[test]
fn weekly_days_starts_from_workdays_for_other_kinds() {
    let dialog_days = FrequencyKind::default_days(Frequency::Daily);
    assert_eq!(dialog_days, Weekdays::workdays(), "默认勾选周一到周五");
    assert_eq!(
        FrequencyKind::default_days(Frequency::WeeklyDays(mon_wed())),
        mon_wed(),
        "已有按星期设置的频率应原样回填"
    );
}
