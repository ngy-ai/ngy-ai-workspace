//! 频率判定：某个任务在目标日期是否需要生成常规行动。

use chrono::{Datelike, NaiveDate};

use crate::model::{Frequency, Task};
use crate::schedule::workday::is_workday;

/// 判断任务在 `today` 是否需要生成常规行动。
///
/// 按星期选择的频率只看今天是星期几：勾了周一和周三，两次生成之间只隔一天也要生成。
/// 工作日的频率再叠一层中国节假日日历：法定节假日跳过，调休补班的周末照常生成。
/// 其余频率按间隔天数判定。判定只依赖频率与 `last_generated_on`，因此对同一输入恒定。
/// 任务是否暂停由调用方先行过滤，本函数不感知状态。
#[must_use]
pub fn is_due(task: &Task, today: NaiveDate) -> bool {
    if task.last_generated_on == Some(today) {
        return false;
    }
    match task.frequency {
        Frequency::WeeklyDays(days) => days.contains(today.weekday()),
        Frequency::Workdays => is_workday(today),
        _ => match task.last_generated_on {
            None => true,
            Some(last) => (today - last).num_days() >= task.frequency.interval_days(),
        },
    }
}
