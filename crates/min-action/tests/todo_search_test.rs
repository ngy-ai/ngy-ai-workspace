//! 018：待办页的范围筛选（今日 / 历史 / 全部）、关键字搜索与目标 / 分类过滤。

use std::path::PathBuf;

use chrono::NaiveDate;
use ngy_min_action::model::{ActionFilter, ActionScope, Frequency, TaskDraft};
use ngy_min_action::store::Store;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ngy-min-action-todo-search-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("测试日期必须合法")
}

fn draft(name: &str) -> TaskDraft {
    TaskDraft {
        name: name.to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    }
}

/// 建两个任务，并为 11-05 ~ 11-07 三天各生成一条行动。
fn seed(store: &Store) {
    let goal = store.create_goal("学习英语", None).expect("创建目标");
    let category = store.create_category(goal, "口语").expect("创建分类");
    store
        .create_task(category, draft("每天跟读十分钟"))
        .expect("创建任务");
    store
        .create_task(category, draft("背单词二十个"))
        .expect("创建任务");
    for day in 5..=7 {
        store
            .generate_day(date(2026, 11, day), 5)
            .expect("生成行动");
    }
}

fn open_store(tag: &str) -> (PathBuf, Store) {
    let dir = temp_dir(tag);
    let store = Store::open(&dir.join("data.db")).expect("应能创建临时数据库");
    seed(&store);
    (dir, store)
}

#[test]
fn today_scope_returns_only_today() {
    let (_dir, store) = open_store("today");
    let today = date(2026, 11, 7);

    let page = store
        .search_actions(today, &ActionFilter::new(ActionScope::Today, ""), None, 20)
        .expect("查询今日");

    assert_eq!(page.actions.len(), 2, "今日应只有两条行动");
    assert!(
        page.actions.iter().all(|action| action.on_date == today),
        "今日范围不应混入其它日期"
    );
    assert!(!page.has_more, "两条不应触发分页");
}

#[test]
fn history_scope_pages_older_days() {
    let (_dir, store) = open_store("history");
    let today = date(2026, 11, 7);

    let first = store
        .search_actions(today, &ActionFilter::new(ActionScope::History, ""), None, 2)
        .expect("第一页");
    assert_eq!(first.actions.len(), 2);
    assert!(first.has_more, "还有更早的行");
    assert!(
        first.actions.iter().all(|action| action.on_date < today),
        "历史范围不应包含今天"
    );
    assert_eq!(first.actions[0].on_date, date(2026, 11, 6), "按日期倒序");

    let second = store
        .search_actions(
            today,
            &ActionFilter::new(ActionScope::History, ""),
            first.next_cursor,
            20,
        )
        .expect("第二页");
    assert!(!second.has_more, "剩余不足一页");
    assert!(
        second
            .actions
            .iter()
            .all(|action| action.on_date == date(2026, 11, 5)),
        "第二页接在游标之后"
    );
}

#[test]
fn all_scope_covers_today_and_history() {
    let (_dir, store) = open_store("all");
    let today = date(2026, 11, 7);

    let page = store
        .search_actions(today, &ActionFilter::new(ActionScope::All, ""), None, 20)
        .expect("查询全部");

    assert_eq!(page.actions.len(), 6, "三天各两条");
    assert_eq!(page.actions[0].on_date, today, "今天排在最前");
}

#[test]
fn keyword_matches_task_name() {
    let (_dir, store) = open_store("keyword-name");
    let today = date(2026, 11, 7);

    let page = store
        .search_actions(
            today,
            &ActionFilter::new(ActionScope::All, "单词"),
            None,
            20,
        )
        .expect("按任务名搜索");

    assert_eq!(page.actions.len(), 3, "只有背单词那条任务的三天行动");
    assert_eq!(page.actions[0].on_date, today);
}

#[test]
fn keyword_matches_note_text() {
    let (_dir, store) = open_store("keyword-note");
    let today = date(2026, 11, 7);
    let action = store
        .search_actions(
            today,
            &ActionFilter::new(ActionScope::Today, "跟读"),
            None,
            20,
        )
        .expect("查询今日")
        .actions
        .first()
        .expect("今日应有行动")
        .id;
    store
        .set_action_note(action, "今天练了连读，注意咬舌")
        .expect("保存备注");

    let page = store
        .search_actions(
            today,
            &ActionFilter::new(ActionScope::Today, "咬舌"),
            None,
            20,
        )
        .expect("按备注搜索");

    assert_eq!(page.actions.len(), 1, "命中备注里的关键字");
    assert_eq!(page.actions[0].id, action);
}

#[test]
fn keyword_is_trimmed_and_matches_ascii_ignoring_case() {
    let (_dir, store) = open_store("keyword-case");
    let today = date(2026, 11, 7);
    let goal = store.create_goal("AI 工程", None).expect("创建目标");
    let category = store.create_category(goal, "论文").expect("创建分类");
    store
        .create_task(category, draft("读 nano-vllm 论文"))
        .expect("创建任务");
    store.generate_day(today, 5).expect("生成行动");

    let page = store
        .search_actions(
            today,
            &ActionFilter::new(ActionScope::Today, "  NANO  "),
            None,
            20,
        )
        .expect("搜索应忽略首尾空白与大小写");

    assert_eq!(page.actions.len(), 1, "应命中一条");
}

/// 目标过滤：只看指定目标下的行动，其它目标的同一天行动被排除。
#[test]
fn goal_filter_narrows_to_that_goal() {
    let (_dir, store) = open_store("filter-goal");
    let today = date(2026, 11, 7);
    let other = store.create_goal("健康", None).expect("创建目标");
    let other_category = store.create_category(other, "运动").expect("创建分类");
    let other_task = store
        .create_task(other_category, draft("做俯卧撑"))
        .expect("创建任务");
    store.generate_day(today, 10).expect("生成行动");

    let goal = store.goals().expect("读回目标")[0].id;
    let page = store
        .search_actions(
            today,
            &ActionFilter::new(ActionScope::All, "").in_goal(Some(goal)),
            None,
            20,
        )
        .expect("按目标过滤");

    assert_eq!(page.actions.len(), 6, "只剩原目标的六条行动");
    assert!(
        page.actions
            .iter()
            .all(|action| action.task_id != other_task),
        "其它目标的行动不应出现"
    );
}

/// 分类过滤：只看指定分类下的行动。
#[test]
fn category_filter_narrows_to_that_category() {
    let (_dir, store) = open_store("filter-category");
    let today = date(2026, 11, 7);
    let goal = store.goals().expect("读回目标")[0].id;
    let other_category = store.create_category(goal, "听力").expect("创建分类");
    store
        .create_task(other_category, draft("听播客十分钟"))
        .expect("创建任务");
    store.generate_day(today, 10).expect("生成行动");

    let category = store
        .all_categories()
        .expect("读回分类")
        .into_iter()
        .find(|category| category.name == "听力")
        .expect("应找到听力分类")
        .id;
    let page = store
        .search_actions(
            today,
            &ActionFilter::new(ActionScope::All, "").in_category(Some(category)),
            None,
            20,
        )
        .expect("按分类过滤");

    let tasks = store.all_tasks().expect("读回任务");
    assert_eq!(page.actions.len(), 1, "只剩听力分类的一条行动");
    assert!(
        page.actions.iter().all(|action| tasks
            .iter()
            .any(|task| task.id == action.task_id && task.category_id == category)),
        "只剩该分类下的任务"
    );
}

/// 任务过滤：只看指定任务生成的行动。
#[test]
fn task_filter_narrows_to_that_task() {
    let (_dir, store) = open_store("filter-task");
    let today = date(2026, 11, 7);
    let task = store
        .all_tasks()
        .expect("读回任务")
        .into_iter()
        .find(|task| task.name == "背单词二十个")
        .expect("应找到任务")
        .id;

    let page = store
        .search_actions(
            today,
            &ActionFilter::new(ActionScope::All, "").in_task(Some(task)),
            None,
            20,
        )
        .expect("按任务过滤");

    assert_eq!(page.actions.len(), 3, "只剩该任务三天的行动");
    assert!(
        page.actions.iter().all(|action| action.task_id == task),
        "其它任务的行动不应出现"
    );
}
