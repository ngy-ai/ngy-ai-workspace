//! 根视图数据桥接的无头验收（T005）。
//!
//! 不依赖 GPU/窗口，直接构造 `MinActionApp` 并断言 `reload()` 从 `Store` 正确载入目标、分类、
//! 任务与分类计数。后续阶段的结构树与三页签都依赖这份状态。

use std::sync::Arc;

use chrono::NaiveDate;

use crate::app::{
    MAIN_MIN_WIDTH, MinActionApp, STRUCTURE_WIDTH_DEFAULT, STRUCTURE_WIDTH_MAX,
    STRUCTURE_WIDTH_MIN, TODO_LIST_WIDTH_DEFAULT, TODO_LIST_WIDTH_MAX, TODO_LIST_WIDTH_MIN,
    TodoTab,
};

use super::divider::DIVIDER_HIT_WIDTH;
use crate::clock::SystemClock;
use crate::model::{ActionScope, ActionStatus, Frequency, TaskDraft};
use crate::store::Store;

/// 在临时目录打开一个空库，便于测试构造数据。
fn open_temp_store(tag: &str) -> Store {
    let dir = std::env::temp_dir().join(format!("ngy-min-action-015-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    Store::open(&dir.join("data.db")).expect("应能创建临时数据库")
}

/// `reload()` 应载入目标、分类、任务，并聚合出分类任务计数。
#[test]
fn reload_loads_goals_categories_tasks_and_counts() {
    let store = open_temp_store("bridge");
    let goal = store.create_goal("AI", None).expect("创建目标");
    let category = store.create_category(goal, "口语").expect("创建分类");
    let draft = TaskDraft {
        name: "朗读课文".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    store.create_task(category, draft).expect("创建任务");

    let app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    assert_eq!(app.all_goals.len(), 1, "应载入 1 个目标");
    assert_eq!(app.all_categories.len(), 1, "应载入 1 个分类");
    assert_eq!(app.all_tasks.len(), 1, "应载入 1 个任务");
    assert_eq!(
        app.task_counts.get(&category),
        Some(&1),
        "分类任务计数应为 1"
    );
    assert_eq!(app.selected_goal, None, "默认应处于「全部」层级");
    assert_eq!(app.selected_category, None, "默认不选中任何分类");
    assert_eq!(app.goal_task_count(goal), 1, "目标任务汇总应为 1");
}

/// 选中目标后进入「目标」层级：展示该目标下所有任务，不自动选中分类。
#[test]
fn select_goal_shows_all_tasks_of_goal() {
    let store = open_temp_store("select");
    let goal1 = store.create_goal("AI", None).expect("目标1");
    let cat1 = store.create_category(goal1, "口语").expect("分类1");
    let cat1b = store.create_category(goal1, "听力").expect("分类1b");
    let goal2 = store.create_goal("健康", None).expect("目标2");
    let cat2 = store.create_category(goal2, "运动").expect("分类2");
    let draft = TaskDraft {
        name: "t".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    store.create_task(cat1, draft.clone()).expect("任务1");
    store.create_task(cat1b, draft.clone()).expect("任务2");
    store.create_task(cat2, draft).expect("任务3");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    app.select_goal(goal1);
    assert_eq!(app.selected_goal, Some(goal1), "应选中目标1");
    assert_eq!(app.selected_category, None, "目标层级不应自动选中分类");
    assert_eq!(app.filtered_tasks().len(), 2, "应展示目标1下全部任务");

    app.select_category(cat1);
    assert_eq!(app.selected_category, Some(cat1), "应选中分类1");
    assert_eq!(app.selected_goal, Some(goal1), "所属目标应同步为目标1");
    assert_eq!(app.filtered_tasks().len(), 1, "分类层级只展示该分类任务");
}

/// 「添加任务」的归属：选中分类就用它，否则回落到第一个分类；没有分类时为 `None`。
#[test]
fn create_task_scope_prefers_selection_then_first_category() {
    let store = open_temp_store("create-scope");
    let goal = store.create_goal("AI", None).expect("目标");
    let first = store.create_category(goal, "口语").expect("分类1");
    let second = store.create_category(goal, "听力").expect("分类2");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    assert_eq!(
        app.create_task_scope(),
        Some(first),
        "没选中分类时应落到第一个分类"
    );

    app.select_category(second);
    assert_eq!(
        app.create_task_scope(),
        Some(second),
        "选中分类后应跟着选中项走"
    );

    let empty = open_temp_store("create-scope-empty");
    let empty_app = MinActionApp::new(empty, Arc::new(SystemClock)).expect("构造根视图");
    assert_eq!(empty_app.create_task_scope(), None, "没有分类时不应猜一个");
}

/// 切换页签应更新当前 tab 状态。
#[test]
fn switch_tab_updates_state() {
    let store = open_temp_store("tab");
    let _goal = store.create_goal("AI", None).expect("目标");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    assert_eq!(app.tab, TodoTab::Tasks, "默认应为任务页");
    app.switch_tab(TodoTab::Todos).expect("切换到待办页");
    assert_eq!(app.tab, TodoTab::Todos, "应切换到待办页");
    app.switch_tab(TodoTab::Stats).expect("切换到统计页");
    assert_eq!(app.tab, TodoTab::Stats, "应切换到统计页");
}

/// 统计页与任务 / 待办同级：切换过去时重新计算统计，展示最新数字。
#[test]
fn switching_to_stats_tab_refreshes_review_stats() {
    let store = open_temp_store("stats-tab");
    let goal = store.create_goal("AI", None).expect("创建目标");
    let category = store.create_category(goal, "口语").expect("创建分类");
    let draft = TaskDraft {
        name: "朗读课文".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    store.create_task(category, draft).expect("创建任务");

    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    assert!(app.review_stats.is_some(), "reload 后应算出统计快照");

    let action_id = app.today_actions.first().expect("今日应有行动").id;
    app.settle_todo(action_id, ActionStatus::Done)
        .expect("结算完成");
    app.switch_tab(TodoTab::Stats).expect("切换到统计页");

    let stats = app.review_stats.as_ref().expect("统计页应有统计快照");
    assert_eq!(stats.tally.done, 1, "切到统计页时应看到刚完成的行动");
}

/// 「编辑」下拉：点击展开，再点收起，显式关闭后为空。
#[test]
fn menu_dropdown_toggles_and_closes() {
    let store = open_temp_store("menu");
    let _goal = store.create_goal("AI", None).expect("目标");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    assert!(!app.menu_open, "初始不应展开下拉");
    app.toggle_menu();
    assert!(app.menu_open, "点击后应展开下拉");
    app.toggle_menu();
    assert!(!app.menu_open, "再次点击同一项应收起");
    app.toggle_menu();
    app.close_menu();
    assert!(!app.menu_open, "关闭后应无展开项");
}

/// 删除目标的影响范围应汇总其下分类与任务数。
#[test]
fn goal_deletion_impact_sums_categories_and_tasks() {
    let store = open_temp_store("impact-goal");
    let goal = store.create_goal("G", None).expect("目标");
    let cat1 = store.create_category(goal, "C1").expect("分类1");
    let cat2 = store.create_category(goal, "C2").expect("分类2");
    let draft = TaskDraft {
        name: "t".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    let _ = store.create_task(cat1, draft.clone());
    let _ = store.create_task(cat2, draft);
    let app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    let impact = app.goal_deletion_impact(goal);
    assert_eq!(impact.categories, 2, "应波及 2 个分类");
    assert_eq!(impact.tasks, 2, "应波及 2 条任务");
}

/// 删除分类的影响范围应只含其下任务数。
#[test]
fn category_deletion_impact_counts_tasks() {
    let store = open_temp_store("impact-cat");
    let goal = store.create_goal("G", None).expect("目标");
    let cat = store.create_category(goal, "C").expect("分类");
    let draft = TaskDraft {
        name: "t".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    let _ = store.create_task(cat, draft);
    let app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    let impact = app.category_deletion_impact(cat);
    assert_eq!(impact.categories, 0, "分类删除不影响其他分类");
    assert_eq!(impact.tasks, 1, "应波及 1 条任务");
}

/// 「全部 / 目标 / 分类」三级选择应逐级收窄任务列表。
#[test]
fn three_level_selection_filters_tasks() {
    let store = open_temp_store("levels");
    let g1 = store.create_goal("G1", None).expect("目标1");
    let c1 = store.create_category(g1, "C1").expect("分类1");
    let c2 = store.create_category(g1, "C2").expect("分类2");
    let g2 = store.create_goal("G2", None).expect("目标2");
    let c3 = store.create_category(g2, "C3").expect("分类3");
    let draft = TaskDraft {
        name: "t".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    store.create_task(c1, draft.clone()).expect("任务1");
    store.create_task(c2, draft.clone()).expect("任务2");
    store.create_task(c3, draft).expect("任务3");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    assert_eq!(app.filtered_tasks().len(), 3, "默认「全部」应展示所有任务");
    app.select_goal(g2);
    assert_eq!(
        app.filtered_tasks().len(),
        1,
        "「目标」层级只展示该目标任务"
    );
    app.select_category(c3);
    assert_eq!(
        app.filtered_tasks().len(),
        1,
        "「分类」层级只展示该分类任务"
    );
    app.select_all();
    assert_eq!(app.selected_goal, None, "「全部」应清除目标选择");
    assert_eq!(app.selected_category, None, "「全部」应清除分类选择");
    assert_eq!(app.filtered_tasks().len(), 3, "「全部」应恢复所有任务");
}

/// 删除选中目标并重载后，选择应回落到「全部」而非指向已删除对象。
#[test]
fn reload_drops_selection_of_deleted_goal() {
    let store = open_temp_store("stale");
    let g1 = store.create_goal("G1", None).expect("目标1");
    let c1 = store.create_category(g1, "C1").expect("分类1");
    let g2 = store.create_goal("G2", None).expect("目标2");
    let c2 = store.create_category(g2, "C2").expect("分类2");
    let draft = TaskDraft {
        name: "t".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    store.create_task(c1, draft.clone()).expect("任务1");
    store.create_task(c2, draft).expect("任务2");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    app.select_category(c1);
    let store = app.store.clone();
    store.delete_goal(g1).expect("删除目标1");
    app.reload().expect("重载应成功");

    assert_eq!(app.selected_goal, None, "失效目标应回落全部");
    assert_eq!(app.selected_category, None, "失效分类应清空");
    assert_eq!(app.filtered_tasks().len(), 1, "应展示剩余任务");
}

/// 切换/载入今日页应生成当天「最小行动」列表（默认每日上限 5）。
#[test]
fn today_tab_generates_actions_for_active_tasks() {
    let store = open_temp_store("today-gen");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    let draft = TaskDraft {
        name: "朗读课文".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    store.create_task(cat, draft).expect("任务");
    let app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    assert_eq!(app.today_actions.len(), 1, "应生成 1 条当日行动");
    assert_eq!(
        app.today_actions[0].status,
        ActionStatus::Pending,
        "新生成行动应为待完成"
    );
}

/// 完成一条今日行动应记为 Done，并可撤销回 Pending。
#[test]
fn today_settle_and_undo() {
    let store = open_temp_store("today-settle");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    let draft = TaskDraft {
        name: "朗读课文".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    store.create_task(cat, draft).expect("任务");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    let action_id = app.today_actions[0].id;
    app.settle_todo(action_id, ActionStatus::Done)
        .expect("结算应成功");
    assert_eq!(
        app.today_actions[0].status,
        ActionStatus::Done,
        "应记为完成"
    );

    app.undo_todo(action_id).expect("撤销应成功");
    assert_eq!(
        app.today_actions[0].status,
        ActionStatus::Pending,
        "撤销后应回到待完成"
    );
}

/// 跳过一条今日行动应记为 Skipped，且可撤销回 Pending。
#[test]
fn today_skip_and_undo() {
    let store = open_temp_store("today-skip");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    let draft = TaskDraft {
        name: "朗读课文".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    store.create_task(cat, draft).expect("任务");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    let action_id = app.today_actions[0].id;
    app.settle_todo(action_id, ActionStatus::Skipped)
        .expect("跳过应成功");
    assert_eq!(
        app.today_actions[0].status,
        ActionStatus::Skipped,
        "应记为跳过"
    );
    app.undo_todo(action_id).expect("撤销应成功");
    assert_eq!(
        app.today_actions[0].status,
        ActionStatus::Pending,
        "撤销后应回到待完成"
    );
}

/// 待办页默认范围是今日：只列今天的行动。
#[test]
fn todo_page_defaults_to_today() {
    let store = open_temp_store("todo-today");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    let draft = TaskDraft {
        name: "朗读课文".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    store.create_task(cat, draft).expect("任务");
    let past = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
    store.generate_day(past, 5).expect("生成过去一天的行动");

    let app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    assert_eq!(app.todo_scope, ActionScope::Today, "默认范围应为今日");
    assert_eq!(app.todos.len(), 1, "今日只有 1 条行动");
    assert_eq!(
        app.todos[0].on_date,
        app.clock.today(),
        "今日范围不应混入历史行动"
    );
}

/// 切到历史范围应载入过去日期的行动，且不含今日行动。
#[test]
fn todo_scope_history_lists_past_actions() {
    let store = open_temp_store("todo-history");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    let draft = TaskDraft {
        name: "朗读课文".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    store.create_task(cat, draft).expect("任务");
    let past = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
    let past_actions = store.generate_day(past, 5).expect("生成过去一天的行动");
    store
        .set_action_note(past_actions[0].id, "历史备注")
        .expect("给历史待办加备注");

    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    app.set_todo_scope(ActionScope::History).expect("切到历史");

    assert_eq!(app.todos.len(), 1, "历史只有 1 条行动");
    assert_eq!(app.todos[0].on_date, past, "应载入过去日期的行动");
    assert!(!app.todo_has_more, "单条不应有更多页");
}

/// 在历史范围里结算一条待办：列表状态与数据层同步。
#[test]
fn todo_settle_writes_through() {
    let store = open_temp_store("todo-settle");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    let draft = TaskDraft {
        name: "朗读课文".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    store.create_task(cat, draft).expect("任务");
    let past = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
    let past_actions = store.generate_day(past, 5).expect("生成过去一天的行动");
    store
        .set_action_note(past_actions[0].id, "历史备注")
        .expect("给历史待办加备注");

    let mut app = MinActionApp::new(store.clone(), Arc::new(SystemClock)).expect("构造根视图");
    app.set_todo_scope(ActionScope::History).expect("切到历史");

    let action_id = app.todos[0].id;
    app.settle_todo(action_id, ActionStatus::Done)
        .expect("结算应成功");
    assert_eq!(app.todos[0].status, ActionStatus::Done, "列表应记为完成");

    let stored = store.actions_on(past).expect("读回过去行动");
    assert!(
        stored
            .iter()
            .any(|a| a.id == action_id && a.status == ActionStatus::Done),
        "数据层应记为完成"
    );

    app.undo_todo(action_id).expect("撤销应成功");
    assert_eq!(
        app.todos[0].status,
        ActionStatus::Pending,
        "撤销后应回到待完成"
    );
}

/// 关键字搜索在应用层生效：命中任务名才留在列表里。
#[test]
fn todo_keyword_filters_list() {
    let store = open_temp_store("todo-keyword");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    for name in ["朗读课文", "背单词"] {
        store
            .create_task(
                cat,
                TaskDraft {
                    name: name.to_owned(),
                    frequency: Frequency::Daily,
                    estimated_minutes: None,
                    description: None,
                },
            )
            .expect("任务");
    }
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    assert_eq!(app.todos.len(), 2, "今日应有两条待办");

    app.set_todo_keyword("单词".to_owned()).expect("搜索");
    assert_eq!(app.todos.len(), 1, "只应剩下命中的那一条");

    app.set_todo_keyword(String::new()).expect("清空关键字");
    assert_eq!(app.todos.len(), 2, "清空后应恢复全部");
}

/// 搜索栏的目标过滤：选中目标后只留该目标下的待办，清空后恢复全部。
#[test]
fn todo_goal_filter_narrows_list() {
    let store = open_temp_store("todo-goal-filter");
    let goal1 = store.create_goal("AI", None).expect("目标1");
    let cat1 = store.create_category(goal1, "口语").expect("分类1");
    let goal2 = store.create_goal("健康", None).expect("目标2");
    let cat2 = store.create_category(goal2, "运动").expect("分类2");
    for (category, name) in [(cat1, "朗读课文"), (cat2, "做俯卧撑")] {
        store
            .create_task(
                category,
                TaskDraft {
                    name: name.to_owned(),
                    frequency: Frequency::Daily,
                    estimated_minutes: None,
                    description: None,
                },
            )
            .expect("任务");
    }
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    assert_eq!(app.todos.len(), 2, "今日应有两条待办");

    app.set_goal_filter(Some(goal1)).expect("按目标过滤");
    assert_eq!(app.selected_goal, Some(goal1), "应记下选中的目标");
    assert_eq!(app.todos.len(), 1, "只留该目标下的待办");

    app.set_goal_filter(None).expect("清除目标过滤");
    assert_eq!(app.selected_goal, None, "「全部目标」应清除选择");
    assert_eq!(app.todos.len(), 2, "清除后应恢复全部");
}

/// 搜索栏的分类过滤：选中分类只留该分类的待办，「全部分类」保留目标、清掉分类。
#[test]
fn todo_category_filter_narrows_list() {
    let store = open_temp_store("todo-category-filter");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat1 = store.create_category(goal, "口语").expect("分类1");
    let cat2 = store.create_category(goal, "听力").expect("分类2");
    for (category, name) in [(cat1, "朗读课文"), (cat2, "听播客")] {
        store
            .create_task(
                category,
                TaskDraft {
                    name: name.to_owned(),
                    frequency: Frequency::Daily,
                    estimated_minutes: None,
                    description: None,
                },
            )
            .expect("任务");
    }
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    assert_eq!(app.todos.len(), 2, "今日应有两条待办");

    app.set_category_filter(Some(cat2)).expect("按分类过滤");
    assert_eq!(app.selected_category, Some(cat2), "应记下选中的分类");
    assert_eq!(app.selected_goal, Some(goal), "所属目标应同步");
    assert_eq!(app.todos.len(), 1, "只留该分类下的待办");

    app.set_category_filter(None).expect("切到全部分类");
    assert_eq!(app.selected_category, None, "应清掉分类");
    assert_eq!(app.selected_goal, Some(goal), "仍保留目标");
    assert_eq!(app.todos.len(), 2, "该目标下恢复全部");
}

/// 搜索栏的任务过滤：选中任务只留该任务的待办，换分类后自动清空。
#[test]
fn todo_task_filter_narrows_list() {
    let store = open_temp_store("todo-task-filter");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat1 = store.create_category(goal, "口语").expect("分类1");
    let cat2 = store.create_category(goal, "听力").expect("分类2");
    let mut tasks = Vec::new();
    for (category, name) in [(cat1, "朗读课文"), (cat2, "听播客")] {
        tasks.push(
            store
                .create_task(
                    category,
                    TaskDraft {
                        name: name.to_owned(),
                        frequency: Frequency::Daily,
                        estimated_minutes: None,
                        description: None,
                    },
                )
                .expect("任务"),
        );
    }
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    assert_eq!(app.todos.len(), 2, "今日应有两条待办");
    assert_eq!(app.todo_task, None, "默认不限任务");

    app.set_task_filter(Some(tasks[0])).expect("按任务过滤");
    assert_eq!(app.todo_task, Some(tasks[0]), "应记下选中的任务");
    assert_eq!(app.selected_category, Some(cat1), "所属分类应同步");
    assert_eq!(app.todos.len(), 1, "只留该任务的待办");

    app.set_category_filter(Some(cat2)).expect("换成另一个分类");
    assert_eq!(app.todo_task, None, "换分类后任务过滤应清空");
    assert_eq!(app.todos.len(), 1, "只留新分类下的待办");
}

/// 换范围或改关键字时收起备注面板，避免右侧停留在已不在列表里的待办。
#[test]
fn changing_filters_closes_note_panel() {
    let store = open_temp_store("todo-filter-reset");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    store
        .create_task(
            cat,
            TaskDraft {
                name: "朗读课文".to_owned(),
                frequency: Frequency::Daily,
                estimated_minutes: None,
                description: None,
            },
        )
        .expect("任务");

    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    app.selected_action = Some(app.todos[0].id);

    app.set_todo_scope(ActionScope::All).expect("切到全部");

    assert_eq!(app.selected_action, None, "换范围后不应保留选中");
}

/// 已无更多页时，加载更多应是空操作（不重复追加、不报错）。
#[test]
fn todo_load_more_noop_when_exhausted() {
    let store = open_temp_store("todo-more");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    let draft = TaskDraft {
        name: "朗读课文".to_owned(),
        frequency: Frequency::Daily,
        estimated_minutes: None,
        description: None,
    };
    store.create_task(cat, draft).expect("任务");
    let past = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
    store.generate_day(past, 5).expect("生成过去一天的行动");

    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    app.set_todo_scope(ActionScope::All).expect("切到全部");

    let before = app.todos.len();
    app.load_todo_more().expect("加载更多应成功");
    assert_eq!(app.todos.len(), before, "无更多页时不应追加");
}

/// 启动时自动清理历史中备注为空且未完成的行动，有备注的保留。
#[test]
fn reload_cleans_blank_unfinished_history_actions() {
    let store = open_temp_store("cleanup-reload");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    for name in ["空白历史", "有备注历史"] {
        store
            .create_task(
                cat,
                TaskDraft {
                    name: name.to_owned(),
                    frequency: Frequency::Daily,
                    estimated_minutes: None,
                    description: None,
                },
            )
            .expect("任务");
    }
    let past = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
    let actions = store.generate_day(past, 5).expect("生成过去一天的行动");
    let noted = actions
        .iter()
        .find(|action| {
            store
                .task(action.task_id)
                .is_ok_and(|task| task.name == "有备注历史")
        })
        .expect("应找到有备注历史任务对应的行动")
        .id;
    store.set_action_note(noted, "保留").expect("保存历史备注");

    let mut app = MinActionApp::new(store.clone(), Arc::new(SystemClock)).expect("构造根视图");
    app.set_todo_scope(ActionScope::History).expect("切到历史");

    assert_eq!(app.todos.len(), 1, "历史中只应留下有备注的行动");
    assert_eq!(app.todos[0].id, noted, "应保留有备注的那条");
    assert_eq!(
        store.actions_on(past).expect("读回历史行动").len(),
        1,
        "空白未完成的历史行动应已删除"
    );
}

/// 跨日后由每日检查入口清理昨天的空白未完成待办。
#[gpui_kit::test]
fn daily_maintenance_cleans_history_when_day_changes(cx: &mut gpui_kit::TestAppContext) {
    use crate::clock::FixedClock;
    use gpui_kit::AppContext as _;

    let store = open_temp_store("cleanup-tick");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    store
        .create_task(
            cat,
            TaskDraft {
                name: "朗读课文".to_owned(),
                frequency: Frequency::Daily,
                estimated_minutes: None,
                description: None,
            },
        )
        .expect("任务");
    let first_day = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
    let clock = Arc::new(FixedClock::new(first_day));
    let store_for_entity = store.clone();
    let clock_for_entity = clock.clone();
    let entity = cx.update(|cx| {
        cx.new(|_| MinActionApp::new(store_for_entity, clock_for_entity).expect("构造根视图"))
    });
    assert_eq!(
        store.actions_on(first_day).expect("读回今日行动").len(),
        1,
        "启动时应生成当天的待办"
    );

    clock.advance_days(1);
    cx.update(|cx| {
        entity.update(cx, |app, cx| {
            let changed = app.check_daily_maintenance(cx).expect("每日检查应成功");
            assert!(changed, "跨日后应清理昨天的空白未完成待办");
        });
    });

    assert!(
        store
            .actions_on(first_day)
            .expect("读回历史行动")
            .is_empty(),
        "昨天的空白未完成待办应被删除"
    );
    entity.read_with(cx, |app, _| {
        assert_eq!(
            app.last_daily_check,
            Some(first_day + chrono::Duration::days(1)),
            "应记下新的检查日期"
        );
    });
}

/// 手工清理不受每日一次限制：当天已经检查过也能立即删除空白未完成历史。
#[gpui_kit::test]
fn manual_cleanup_runs_even_after_daily_check(cx: &mut gpui_kit::TestAppContext) {
    use crate::clock::FixedClock;
    use gpui_kit::AppContext as _;

    let store = open_temp_store("cleanup-manual");
    let today = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
    let past = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let clock = Arc::new(FixedClock::new(today));
    // 先构造根视图让今天的每日检查跑完并记下日期，再补历史数据。
    let entity = cx.update(|cx| {
        cx.new(|_| MinActionApp::new(store.clone(), clock.clone()).expect("构造根视图"))
    });

    let goal = store.create_goal("AI", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    for name in ["空白历史", "有备注历史"] {
        store
            .create_task(
                cat,
                TaskDraft {
                    name: name.to_owned(),
                    frequency: Frequency::Daily,
                    estimated_minutes: None,
                    description: None,
                },
            )
            .expect("任务");
    }
    let past_actions = store.generate_day(past, 5).expect("生成历史行动");
    let noted = past_actions
        .iter()
        .find(|action| {
            store
                .task(action.task_id)
                .is_ok_and(|task| task.name == "有备注历史")
        })
        .expect("应有有备注历史任务对应的行动")
        .id;
    let blank = past_actions
        .iter()
        .find(|action| action.id != noted)
        .expect("应有空白历史行动")
        .id;
    store.set_action_note(noted, "保留").expect("保存历史备注");

    entity.update(cx, |app, cx| {
        app.reload().expect("重新载入任务");
        assert_eq!(app.last_daily_check, Some(today), "当天每日检查已经跑过");
        app.set_todo_scope(ActionScope::History).expect("切到历史");
        app.selected_action = Some(blank);
        let deleted = app.cleanup_history_now(cx).expect("手工清理应成功");
        assert_eq!(deleted, 1, "应只删除备注为空的未完成历史");
        assert_eq!(app.todos.len(), 1, "历史列表应只剩有备注的一条");
        assert_eq!(app.todos[0].id, noted, "有备注的历史行动应保留");
        assert_eq!(app.selected_action, None, "被删行动应从选中态移除");
        assert_eq!(
            app.history_notice.as_deref(),
            Some("已清理 1 条备注为空的历史待办"),
            "应给出清理结果提示"
        );

        let again = app.cleanup_history_now(cx).expect("再次手工清理应成功");
        assert_eq!(again, 0, "没有可清理项时应返回 0");
        assert_eq!(
            app.history_notice.as_deref(),
            Some("没有可清理的历史待办"),
            "空结果也应给出提示"
        );
    });
    assert_eq!(
        store.actions_on(past).expect("读回历史行动").len(),
        1,
        "空白未完成的历史行动应已删除"
    );
}

/// 历史范围展示「清理空白历史」按钮，点击后立即清理并显示结果。
#[gpui_kit::test]
fn history_scope_cleanup_button_triggers_manual_cleanup(cx: &mut gpui_kit::TestAppContext) {
    use crate::clock::FixedClock;
    use gpui_kit::AppContext as _;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px,
    };

    struct Harness {
        app: Entity<MinActionApp>,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(1200.)).h(px(800.)).child(self.app.clone())
        }
    }

    cx.update(gpui_kit::init);
    let store = open_temp_store("cleanup-manual-ui");
    let goal = store.create_goal("AI", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    store
        .create_task(
            cat,
            TaskDraft {
                name: "朗读课文".to_owned(),
                frequency: Frequency::Daily,
                estimated_minutes: None,
                description: None,
            },
        )
        .expect("任务");
    let today = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
    let past = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let clock = Arc::new(FixedClock::new(today));
    let store_for_app = store.clone();
    let entity =
        cx.update(|cx| cx.new(|_| MinActionApp::new(store_for_app, clock).expect("构造根视图")));
    entity.update(cx, |app, cx| {
        app.switch_tab(TodoTab::Todos).expect("切到待办");
        cx.notify();
    });

    // 每日检查跑过之后再补一条历史行动，验证按钮的手工触发。
    store.generate_day(past, 5).expect("生成历史行动");
    entity.update(cx, |app, cx| {
        app.set_todo_scope(ActionScope::History).expect("切到历史");
        cx.notify();
    });

    let handle = cx.add_window(move |_window, _cx| Harness {
        app: entity.clone(),
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let button = window
            .try_find("todo-cleanup-history")
            .expect("历史范围应显示清理按钮");
        assert!(button.visible(), "清理按钮应可见");
        window.click("todo-cleanup-history", cx);
        window.render_frame(cx);
        let notice = window
            .try_find("todo-cleanup-notice")
            .expect("点击后应显示清理结果提示");
        assert!(notice.visible(), "清理结果提示应可见");
    })
    .expect("更新窗口");

    assert!(
        store.actions_on(past).expect("读回历史行动").is_empty(),
        "手工清理应删除空白历史待办"
    );
}

/// 设置每日上限应持久化并可回读。
#[test]
fn set_daily_cap_persists() {
    let store = open_temp_store("cap-set");
    let mut app = MinActionApp::new(store.clone(), Arc::new(SystemClock)).expect("构造根视图");

    app.set_daily_cap(3).expect("设置上限应成功");
    assert_eq!(app.daily_cap, 3, "内存状态应更新");
    assert_eq!(store.daily_cap().expect("读回上限"), 3, "数据层应持久化");
}

/// 越界的每日上限应被拒绝，且状态保持不变。
#[test]
fn set_daily_cap_rejects_out_of_range() {
    let store = open_temp_store("cap-invalid");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    let before = app.daily_cap;

    assert!(app.set_daily_cap(0).is_err(), "0 应越界被拒");
    assert!(app.set_daily_cap(99).is_err(), "99 应越界被拒");
    assert_eq!(app.daily_cap, before, "失败后状态不应改变");
}

/// 拖动分隔条应让结构树宽度随位移变化，并被夹在可读区间内。
#[test]
fn drag_structure_divider_resizes_within_bounds() {
    let store = open_temp_store("structure-width");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    assert_eq!(
        app.structure_width, STRUCTURE_WIDTH_DEFAULT,
        "默认宽度应与常量一致"
    );

    app.begin_structure_resize(100.);
    app.drag_structure_resize(160.);
    assert_eq!(
        app.structure_width,
        STRUCTURE_WIDTH_DEFAULT + 60.,
        "向右拖 60px 应加宽 60px"
    );

    app.drag_structure_resize(10_000.);
    assert_eq!(app.structure_width, STRUCTURE_WIDTH_MAX, "宽度应被上限夹住");

    app.drag_structure_resize(-10_000.);
    assert_eq!(app.structure_width, STRUCTURE_WIDTH_MIN, "宽度应被下限夹住");

    app.end_structure_resize();
    assert!(app.structure_resize.is_none(), "松开后应清掉拖动起点");
}

/// 拖动结构树分隔条时右侧要有最小宽度：窗口不够宽就把结构树夹住，不让内容区变形。
#[test]
fn drag_structure_divider_keeps_content_min_width() {
    let store = open_temp_store("structure-width-right-min");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    app.viewport_width = 800.;

    app.begin_structure_resize(100.);
    app.drag_structure_resize(10_000.);

    assert_eq!(
        app.structure_width,
        800. - DIVIDER_HIT_WIDTH - MAIN_MIN_WIDTH,
        "拖到底时结构树应停在「窗口宽 - 分隔条 - 右侧最小宽」"
    );
}

/// 窗口窄得连右侧最小宽度都放不下时，结构树退回自己的下限而不是继续挤右侧。
#[test]
fn drag_structure_divider_falls_back_to_min_on_tiny_window() {
    let store = open_temp_store("structure-width-tiny");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    app.viewport_width = 300.;

    app.begin_structure_resize(100.);
    app.drag_structure_resize(10_000.);

    assert_eq!(
        app.structure_width, STRUCTURE_WIDTH_MIN,
        "窗口太窄时结构树应退回下限"
    );
}

/// 窗口变窄要跟着夹紧结构树，否则右侧内容会被挤变形。
#[test]
fn fit_panel_widths_shrinks_structure_on_narrow_window() {
    let store = open_temp_store("structure-width-fit");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    app.fit_panel_widths(1000.);
    assert_eq!(
        app.structure_width, STRUCTURE_WIDTH_DEFAULT,
        "窗口够宽时保持原宽度"
    );

    app.fit_panel_widths(560.);
    assert_eq!(
        app.structure_width, STRUCTURE_WIDTH_MIN,
        "窗口变窄后结构树应被夹到下限"
    );
}

/// 没有按下分隔条时的鼠标移动不应改变宽度。
#[test]
fn drag_without_press_keeps_width() {
    let store = open_temp_store("structure-width-idle");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    app.drag_structure_resize(500.);
    assert_eq!(
        app.structure_width, STRUCTURE_WIDTH_DEFAULT,
        "未开始拖动时不应改宽度"
    );
}

/// 拖动待办列表分隔条应让列表宽度随位移变化，并被夹在可读区间内。
#[test]
fn drag_todo_divider_resizes_within_bounds() {
    let store = open_temp_store("todo-width");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");
    assert_eq!(
        app.todo_list_width, TODO_LIST_WIDTH_DEFAULT,
        "默认宽度应与常量一致"
    );

    app.begin_todo_list_resize(300.);
    app.drag_todo_list_resize(240.);
    assert_eq!(
        app.todo_list_width,
        TODO_LIST_WIDTH_DEFAULT - 60.,
        "向左拖 60px 应减宽 60px"
    );

    app.drag_todo_list_resize(-10_000.);
    assert_eq!(app.todo_list_width, TODO_LIST_WIDTH_MIN, "宽度应被下限夹住");

    app.drag_todo_list_resize(10_000.);
    assert_eq!(app.todo_list_width, TODO_LIST_WIDTH_MAX, "宽度应被上限夹住");

    app.end_todo_list_resize();
    assert!(app.todo_list_resize.is_none(), "松开后应清掉拖动起点");
}

/// 两个分隔条各管各的：拖动结构树不影响待办列表宽度，反之亦然。
#[test]
fn dividers_resize_independently() {
    let store = open_temp_store("divider-independent");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    app.begin_structure_resize(100.);
    app.drag_structure_resize(200.);
    app.end_structure_resize();
    assert_eq!(
        app.todo_list_width, TODO_LIST_WIDTH_DEFAULT,
        "拖动结构树不应改待办列表宽度"
    );

    app.begin_todo_list_resize(400.);
    app.drag_todo_list_resize(500.);
    app.end_todo_list_resize();
    assert_eq!(
        app.structure_width,
        STRUCTURE_WIDTH_DEFAULT + 100.,
        "拖动待办列表不应改结构树宽度"
    );
}

/// 待办备注的媒体按钮可从 S3 存储选择对象并插入正文。
#[gpui_kit::test]
fn note_media_can_be_inserted_from_s3(cx: &mut gpui_kit::TestAppContext) {
    use crate::attachment::{AttachmentBackend, RemoteMediaObject, supported_media_kind};
    use crate::clock::FixedClock;
    use crate::model::{ActionId, MediaKind};
    use gpui_kit::test::{TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{
        AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
        Window, div, px,
    };

    struct FakeS3 {
        objects: Vec<(String, Vec<u8>)>,
    }

    impl AttachmentBackend for FakeS3 {
        fn stored(&self, _: ActionId, _: &str) {}
        fn removed(&self, _: ActionId, _: &str) {}
        fn fetch(&self, _: ActionId, _: &str, _: &std::path::Path) -> Result<bool, String> {
            Ok(false)
        }
        fn list_remote_media(&self, kind: MediaKind) -> Result<Vec<RemoteMediaObject>, String> {
            Ok(self
                .objects
                .iter()
                .filter_map(|(key, bytes)| {
                    let file_name = key.rsplit('/').next()?.to_owned();
                    let found = supported_media_kind(std::path::Path::new(&file_name))?;
                    (found == kind).then(|| RemoteMediaObject {
                        key: key.clone(),
                        file_name,
                        byte_size: bytes.len() as u64,
                        etag: "etag".to_owned(),
                        kind,
                    })
                })
                .collect())
        }
        fn fetch_remote_media(
            &self,
            object: &RemoteMediaObject,
            local_path: &std::path::Path,
        ) -> Result<bool, String> {
            let Some((_, bytes)) = self.objects.iter().find(|(key, _)| key == &object.key) else {
                return Ok(false);
            };
            std::fs::write(local_path, bytes).map_err(|error| error.to_string())?;
            Ok(true)
        }
    }

    struct Harness {
        app: Entity<MinActionApp>,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(1200.)).h(px(800.)).child(self.app.clone())
        }
    }

    fn click_label(window: &mut Window, label: &str, cx: &mut gpui_kit::App) {
        let bounds = window.find_by_label(label).bounds();
        let target = gpui_kit::point(
            bounds.origin.x + bounds.size.width / 2.,
            bounds.origin.y + bounds.size.height / 2.,
        );
        window.pointer_down(target, gpui_kit::MouseButton::Left, cx);
        window.pointer_up(target, gpui_kit::MouseButton::Left, cx);
    }

    cx.update(gpui_kit::init);
    let store = open_temp_store("note-s3-media");
    let goal = store.create_goal("学习", None).expect("目标");
    let cat = store.create_category(goal, "口语").expect("分类");
    store
        .create_task(
            cat,
            TaskDraft {
                name: "跟读".to_owned(),
                frequency: Frequency::Daily,
                estimated_minutes: None,
                description: None,
            },
        )
        .expect("任务");
    store.set_attachment_backend(Arc::new(FakeS3 {
        objects: vec![(
            "min-action/attachments/9/录音.mp3".to_owned(),
            b"s3-audio".to_vec(),
        )],
    }));
    let today = NaiveDate::from_ymd_opt(2026, 12, 23).expect("测试日期");
    let store_for_app = store.clone();
    let entity = cx.update(|cx| {
        cx.new(|_| {
            MinActionApp::new(store_for_app, Arc::new(FixedClock::new(today))).expect("构造根视图")
        })
    });
    let action = cx.update(|cx| entity.read(cx).todos.first().expect("今日行动").id);
    entity.update(cx, |app, cx| {
        app.switch_tab(TodoTab::Todos).expect("切到待办");
        cx.notify();
    });

    let handle = cx.add_window(move |window, cx| {
        entity.update(cx, |app, cx| {
            app.select_todo(Some(action), window, cx);
            cx.notify();
        });
        Harness {
            app: entity.clone(),
        }
    });
    let handle: gpui_kit::AnyWindowHandle = handle.into();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("ins-audio", cx);
        window.render_frame(cx);
        assert!(
            window.try_find_by_label("从本地插入").is_some(),
            "媒体按钮菜单应提供「从本地插入」"
        );
        assert!(
            window.try_find_by_label("从 S3 存储插入").is_some(),
            "媒体按钮菜单应提供「从 S3 存储插入」"
        );
        click_label(window, "从 S3 存储插入", cx);
        window.render_frame(cx);
    })
    .expect("更新窗口");
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("s3-media-dialog").is_some(),
            "应打开 S3 媒体选择对话框"
        );
        window.click("s3-media-row-0", cx);
        window.render_frame(cx);
        window.click("s3-media-insert", cx);
        window.render_frame(cx);
    })
    .expect("更新窗口");
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("s3-media-dialog").is_none(),
            "插入完成后应关闭 S3 媒体选择对话框"
        );
        window.click("note-save", cx);
        window.render_frame(cx);
    })
    .expect("更新窗口");

    let rows = store.action_media(action).expect("列出备注媒体");
    assert_eq!(rows.len(), 1, "应写入一条备注媒体记录");
    assert_eq!(rows[0].kind, MediaKind::Audio);
    assert_eq!(rows[0].original_name, "录音.mp3");
    let note = store
        .action_note(action)
        .expect("读取备注")
        .expect("保存后应有备注");
    assert!(
        note.contains("!audio[录音.mp3]("),
        "备注正文应插入 S3 媒体的引用，实际为：{note}"
    );
}
