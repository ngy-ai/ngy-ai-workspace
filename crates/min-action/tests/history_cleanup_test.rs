//! 历史待办清理：删除过去日期里备注为空且未完成的行动。

use chrono::NaiveDate;
use ngy_min_action::model::{Action, ActionStatus, Frequency, MediaKind, TaskDraft};
use ngy_min_action::store::Store;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("测试用的日期必须合法")
}

fn open_store(tag: &str) -> Store {
    let dir =
        std::env::temp_dir().join(format!("ngy-min-action-test-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Store::open(&dir.join("data.db")).expect("应能创建临时数据库")
}

fn draft(name: &str) -> TaskDraft {
    TaskDraft {
        name: name.to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    }
}

fn action_for(actions: &[Action], task_id: ngy_min_action::model::TaskId) -> Action {
    actions
        .iter()
        .find(|action| action.task_id == task_id)
        .expect("应存在对应任务的行动")
        .clone()
}

#[test]
fn cleanup_deletes_blank_unfinished_history_actions_only() {
    let store = open_store("cleanup-basic");
    let goal = store.create_goal("目标", None).expect("创建目标");
    let category = store.create_category(goal, "分类").expect("创建分类");
    let tasks = [
        "待完成无备注",
        "待完成有备注",
        "已完成无备注",
        "已跳过无备注",
        "待完成有媒体",
    ]
    .map(|name| store.create_task(category, draft(name)).expect("创建任务"));

    let past = date(2026, 12, 1);
    let today = date(2026, 12, 5);
    let past_actions = store.generate_day(past, 20).expect("生成历史行动");
    store.generate_day(today, 20).expect("生成今日行动");

    let pending_blank = action_for(&past_actions, tasks[0]);
    let noted = action_for(&past_actions, tasks[1]);
    let done = action_for(&past_actions, tasks[2]);
    let skipped = action_for(&past_actions, tasks[3]);
    let media = action_for(&past_actions, tasks[4]);

    store
        .set_action_note(noted.id, "保留这条")
        .expect("保存备注");
    store
        .settle_action(done.id, ActionStatus::Done)
        .expect("标记完成");
    store
        .settle_action(skipped.id, ActionStatus::Skipped)
        .expect("标记跳过");
    store
        .add_action_media(media.id, MediaKind::Image, "a.png", "a.png", 10)
        .expect("记录备注媒体");

    let deleted = store.cleanup_history_actions(today).expect("清理历史待办");
    let mut deleted_ids: Vec<i64> = deleted.iter().map(|id| id.0).collect();
    deleted_ids.sort_unstable();
    let mut expected = vec![pending_blank.id.0, skipped.id.0];
    expected.sort_unstable();
    assert_eq!(
        deleted_ids, expected,
        "只应删除历史中备注为空且未完成的行动"
    );

    let remaining_past = store.actions_on(past).expect("读回历史行动");
    let remaining_ids: Vec<i64> = remaining_past.iter().map(|action| action.id.0).collect();
    for keep in [noted.id, done.id, media.id] {
        assert!(
            remaining_ids.contains(&keep.0),
            "有备注、已完成或带备注媒体的历史行动应保留"
        );
    }
    assert_eq!(remaining_past.len(), 3, "历史应只剩 3 条行动");
    assert_eq!(
        store.actions_on(today).expect("读回今日行动").len(),
        5,
        "今天的行动不应被清理"
    );
}

#[test]
fn daily_cleanup_runs_at_most_once_per_day_and_again_next_day() {
    let store = open_store("cleanup-daily");
    let goal = store.create_goal("目标", None).expect("创建目标");
    let category = store.create_category(goal, "分类").expect("创建分类");
    store
        .create_task(category, draft("每日任务"))
        .expect("创建任务");

    let today = date(2026, 12, 5);
    let first_day = date(2026, 12, 1);
    let second_day = date(2026, 12, 2);
    assert_eq!(
        store
            .generate_day(first_day, 5)
            .expect("生成历史行动")
            .len(),
        1
    );

    let deleted = store
        .cleanup_history_actions_daily(today)
        .expect("首次每日清理");
    assert_eq!(deleted.len(), 1, "首次检查应删除 1 条历史空白待办");

    // 同一天再生成一条历史待办：当天已经检查过，不应再次清理。
    assert_eq!(
        store
            .generate_day(second_day, 5)
            .expect("再生成一条历史行动")
            .len(),
        1
    );
    let again = store
        .cleanup_history_actions_daily(today)
        .expect("同日再次清理");
    assert!(again.is_empty(), "同一天第二次检查应直接跳过");
    assert_eq!(
        store.actions_on(second_day).expect("读回历史行动").len(),
        1,
        "跳过检查时行动应保持不变"
    );

    let deleted_next = store
        .cleanup_history_actions_daily(today + chrono::Duration::days(1))
        .expect("次日清理");
    assert_eq!(deleted_next.len(), 1, "次日检查应清理前一天留下的行动");
    assert!(
        store
            .actions_on(second_day)
            .expect("读回历史行动")
            .is_empty()
    );
}
