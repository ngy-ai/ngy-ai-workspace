//! 新建目标 / 分类 / 任务的写库行为验收。

use std::sync::Arc;

use crate::app::MinActionApp;
use crate::app::create_dialog::{CreateKind, CreatePlacement, create_entity, resolve_scope};
use crate::clock::SystemClock;
use crate::model::Frequency;
use crate::store::Store;

/// 在临时目录打开一个空库，便于测试构造数据。
fn temp_store(tag: &str) -> Store {
    let dir = std::env::temp_dir().join(format!("ngy-min-action-016-create-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    Store::open(&dir.join("data.db")).expect("应能创建临时数据库")
}

/// 新建任务内嵌在任务页右侧，目标与分类仍用弹窗——这条路由不能被悄悄改回去。
#[test]
fn task_creation_is_inline_and_the_rest_stay_modal() {
    assert_eq!(
        CreatePlacement::of(CreateKind::Task { category: None }),
        CreatePlacement::Inline,
        "添加任务应内嵌到任务页，而不是弹窗"
    );
    assert_eq!(
        CreatePlacement::of(CreateKind::Goal),
        CreatePlacement::Modal,
        "新建目标仍是弹窗"
    );
    assert_eq!(
        CreatePlacement::of(CreateKind::Category { goal: None }),
        CreatePlacement::Modal,
        "新建分类仍是弹窗"
    );
}

#[test]
fn create_goal_writes_store() {
    let store = temp_store("goal");
    create_entity(&store, CreateKind::Goal, "写作", "").expect("创建目标应成功");

    let goals = store.goals().expect("读取目标");
    assert_eq!(goals.len(), 1, "应写入 1 个目标");
    assert_eq!(goals[0].name, "写作", "名称应写库");
}

#[test]
fn create_category_writes_store_under_chosen_goal() {
    let store = temp_store("category");
    let goal = store.create_goal("健康", None).expect("创建目标");
    create_entity(
        &store,
        CreateKind::Category { goal: Some(goal) },
        "运动",
        "",
    )
    .expect("创建分类应成功");

    let categories = store.all_categories().expect("读取分类");
    assert_eq!(categories.len(), 1, "应写入 1 个分类");
    assert_eq!(categories[0].name, "运动", "名称应写库");
    assert_eq!(categories[0].goal_id, goal, "分类应归属所选目标");
}

#[test]
fn create_task_writes_store_under_chosen_category() {
    let store = temp_store("task");
    let goal = store.create_goal("健康", None).expect("创建目标");
    let category = store.create_category(goal, "运动").expect("创建分类");
    create_entity(
        &store,
        CreateKind::Task {
            category: Some(category),
        },
        "晨跑",
        "",
    )
    .expect("创建任务应成功");

    let tasks = store.all_tasks().expect("读取任务");
    assert_eq!(tasks.len(), 1, "应写入 1 条任务");
    assert_eq!(tasks[0].name, "晨跑", "名称应写库");
    assert_eq!(tasks[0].category_id, category, "任务应归属所选分类");
    assert_eq!(tasks[0].frequency, Frequency::Daily, "新任务默认每天一次");
    assert_eq!(tasks[0].description, None, "没填内容时不应留下空串");
}

#[test]
fn create_task_saves_trimmed_description() {
    let store = temp_store("task-content");
    let goal = store.create_goal("健康", None).expect("创建目标");
    let category = store.create_category(goal, "运动").expect("创建分类");
    create_entity(
        &store,
        CreateKind::Task {
            category: Some(category),
        },
        "晨跑",
        "  **三公里**热身\n",
    )
    .expect("创建任务应成功");

    let tasks = store.all_tasks().expect("读取任务");
    assert_eq!(
        tasks[0].description.as_deref(),
        Some("**三公里**热身"),
        "新建任务时填写的内容应写库，并去掉首尾空白"
    );
}

#[test]
fn create_without_scope_fails_with_readable_hint() {
    let store = temp_store("no-scope");
    let category_error = create_entity(&store, CreateKind::Category { goal: None }, "分类", "")
        .expect_err("无目标时创建分类应失败");
    let task_error = create_entity(&store, CreateKind::Task { category: None }, "任务", "")
        .expect_err("无分类时创建任务应失败");

    assert!(category_error.contains("目标"), "提示应指向先建目标");
    assert!(task_error.contains("分类"), "提示应指向先建分类");
    assert!(
        store.all_categories().expect("读取分类").is_empty(),
        "不应写入分类"
    );
    assert!(
        store.all_tasks().expect("读取任务").is_empty(),
        "不应写入任务"
    );
}

#[test]
fn create_rejects_duplicate_name() {
    let store = temp_store("duplicate");
    create_entity(&store, CreateKind::Goal, "写作", "").expect("首次创建应成功");
    let error =
        create_entity(&store, CreateKind::Goal, "写作", "").expect_err("同名目标应被数据层拒绝");

    assert!(error.contains("写作"), "错误文案应含冲突名称");
    assert_eq!(
        store.goals().expect("读取目标").len(),
        1,
        "不应写入重复目标"
    );
}

/// 新建任务的归属跟着左侧结构树的当前选择走：左侧点别的分类，右侧「归属」跟着变，
/// 写库也落到同一个分类上。
#[test]
fn task_scope_follows_structure_selection() {
    let store = temp_store("task-scope");
    let goal = store.create_goal("AI", None).expect("创建目标");
    let spoken = store.create_category(goal, "口语").expect("创建分类");
    let listening = store.create_category(goal, "听力").expect("创建分类");
    let mut app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    app.select_category(spoken);
    let (kind, label) = resolve_scope(CreateKind::Task { category: None }, &app);
    assert_eq!(
        kind,
        CreateKind::Task {
            category: Some(spoken)
        },
        "写库应落到左侧选中的分类"
    );
    assert_eq!(label, "归属：口语", "右侧归属应显示左侧选中的分类");

    app.select_category(listening);
    let (kind, label) = resolve_scope(CreateKind::Task { category: None }, &app);
    assert_eq!(
        kind,
        CreateKind::Task {
            category: Some(listening)
        },
        "左侧换成别的分类后，写库目标应同步"
    );
    assert_eq!(label, "归属：听力", "左侧换成别的分类后，归属文案应同步");
}

/// 没选中分类时不猜一个「看起来像」的归属，而是给出可执行的提示。
#[test]
fn task_scope_without_selection_asks_for_category() {
    let store = temp_store("task-scope-empty");
    let goal = store.create_goal("AI", None).expect("创建目标");
    let _category = store.create_category(goal, "口语").expect("创建分类");
    let app = MinActionApp::new(store, Arc::new(SystemClock)).expect("构造根视图");

    let (kind, label) = resolve_scope(CreateKind::Task { category: None }, &app);
    assert_eq!(
        kind,
        CreateKind::Task { category: None },
        "未选中时不应乱指"
    );
    assert!(
        label.contains("分类"),
        "提示应指向先选分类，实际是：{label}"
    );
}
