//! 012：待办备注、图片行、历史分页与 schema 增量升级。

use std::path::PathBuf;

use chrono::NaiveDate;
use ngy_min_action::model::{
    ActionFilter, ActionId, ActionScope, ActionStatus, DomainError, Frequency, MediaKind,
    TaskDraft, validate_note,
};
use ngy_min_action::store::Store;
use rusqlite::Connection;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ngy-min-action-note-test-{}-{tag}",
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

fn open_store(tag: &str) -> (PathBuf, Store) {
    let dir = temp_dir(tag);
    let store = Store::open(&dir.join("data.db")).expect("应能创建临时数据库");
    (dir, store)
}

fn seed_today_action(store: &Store) -> ActionId {
    let goal = store.create_goal("学习英语", None).expect("创建目标");
    let category = store.create_category(goal, "口语").expect("创建分类");
    store
        .create_task(category, draft("每天跟读十分钟"))
        .expect("创建任务");
    let actions = store.generate_day(date(2026, 11, 7), 5).expect("生成行动");
    actions.first().expect("当天应有行动").id
}

#[test]
fn note_round_trips_and_clears() {
    let (_dir, store) = open_store("note-roundtrip");
    let action = seed_today_action(&store);

    assert_eq!(store.action_note(action).expect("读取备注"), None);
    store
        .set_action_note(action, "  今天练了连读  ")
        .expect("保存备注");
    assert_eq!(
        store.action_note(action).expect("读取备注"),
        Some("今天练了连读".to_owned())
    );

    store.set_action_note(action, "   ").expect("清空备注");
    assert_eq!(store.action_note(action).expect("读取备注"), None);
}

#[test]
fn note_validation_rejects_overlong_and_control_chars() {
    assert!(validate_note("   ").expect("空备注合法").is_none());
    assert!(validate_note(&"长".repeat(2001)).is_err());
    assert!(validate_note("第一行\u{0007}第二行").is_err());
    assert_eq!(
        validate_note("第一行\n第二行").expect("换行合法"),
        Some("第一行\n第二行".to_owned())
    );

    let (_dir, store) = open_store("note-invalid");
    let action = seed_today_action(&store);
    let error = store
        .set_action_note(action, &"长".repeat(2001))
        .expect_err("超长备注必须被拒绝");
    assert!(matches!(error, DomainError::InvalidValue { .. }));
}

#[test]
fn media_can_be_added_listed_and_deleted() {
    let (_dir, store) = open_store("media-rows");
    let action = seed_today_action(&store);

    let first = store
        .add_action_media(
            action,
            MediaKind::Audio,
            "1700000000_a.mp3",
            "录音 A.mp3",
            1024,
        )
        .expect("新增音频");
    let second = store
        .add_action_media(
            action,
            MediaKind::Video,
            "1700000001_b.mp4",
            "演示 B.mp4",
            2048,
        )
        .expect("新增视频");

    let media = store.action_media(action).expect("列出备注媒体");
    assert_eq!(media.len(), 2);
    assert_eq!(media[0].original_name, "录音 A.mp3");
    assert_eq!(media[0].kind, MediaKind::Audio);
    assert_eq!(media[1].byte_size, 2048);
    assert_eq!(media[1].kind, MediaKind::Video);

    let removed = store.delete_action_media(second.id).expect("删除视频行");
    assert_eq!(removed.file_name, "1700000001_b.mp4");
    assert_eq!(store.action_media(action).expect("列出备注媒体").len(), 1);

    let missing = store
        .delete_action_media(first.id)
        .expect("删除最后一条媒体行");
    assert_eq!(missing.original_name, "录音 A.mp3");
    assert!(store.action_media(action).expect("列出备注媒体").is_empty());
}

#[test]
fn schema_v4_upgrade_keeps_existing_media_as_images() {
    let dir = temp_dir("schema-v4");
    std::fs::create_dir_all(&dir).expect("创建测试目录");
    let path = dir.join("data.db");

    {
        let connection = Connection::open(&path).expect("创建旧库");
        connection
            .execute_batch(
                "CREATE TABLE actions (id INTEGER PRIMARY KEY, task_id INTEGER, on_date TEXT,
                     kind TEXT, review_level INTEGER, status TEXT, seq INTEGER,
                     created_at TEXT, settled_at TEXT, note TEXT, UNIQUE(task_id, on_date));
                 CREATE TABLE action_images (
                     id INTEGER PRIMARY KEY, action_id INTEGER NOT NULL, file_name TEXT NOT NULL,
                     original_name TEXT NOT NULL, byte_size INTEGER NOT NULL,
                     created_at TEXT NOT NULL, UNIQUE(action_id, file_name));
                 INSERT INTO actions VALUES (1, 1, '2026-11-29', 'regular', NULL, 'done', 1,
                     '2026-11-29', '2026-11-29', '旧备注');
                 INSERT INTO action_images VALUES (1, 1, '1700000000_a.png', '旧图.png', 1024,
                     '2026-11-29');
                 PRAGMA user_version = 4;",
            )
            .expect("写入 v4 结构");
    }

    let store = Store::open(&path).expect("v4 库应能升级");
    let media = store.action_media(ActionId(1)).expect("列出备注媒体");
    assert_eq!(media.len(), 1, "升级不能丢掉既有附件行");
    assert_eq!(
        media[0].kind,
        MediaKind::Image,
        "旧图片行升级后仍按图片展示"
    );
    assert_eq!(media[0].file_name, "1700000000_a.png");
    assert_eq!(
        store.action_note(ActionId(1)).expect("读备注"),
        Some("旧备注".to_owned())
    );
}

#[test]
fn history_pages_are_ordered_and_do_not_repeat() {
    let (_dir, store) = open_store("history-page");
    let goal = store.create_goal("健身", None).expect("创建目标");
    let category = store.create_category(goal, "力量").expect("创建分类");
    store
        .create_task(category, draft("俯卧撑"))
        .expect("创建任务");

    for day in 1..=5 {
        store
            .generate_day(date(2026, 11, day), 5)
            .expect("生成历史");
    }

    let today = date(2026, 11, 7);
    let first = store
        .search_actions(today, &ActionFilter::new(ActionScope::History, ""), None, 2)
        .expect("第一页");
    assert_eq!(first.actions.len(), 2);
    assert_eq!(first.actions[0].on_date, date(2026, 11, 5));
    assert_eq!(first.actions[1].on_date, date(2026, 11, 4));
    assert!(first.has_more);

    let second = store
        .search_actions(
            today,
            &ActionFilter::new(ActionScope::History, ""),
            first.next_cursor,
            2,
        )
        .expect("第二页");
    assert_eq!(second.actions[0].on_date, date(2026, 11, 3));
    assert_eq!(second.actions[1].on_date, date(2026, 11, 2));
    assert!(second.has_more);

    let third = store
        .search_actions(
            today,
            &ActionFilter::new(ActionScope::History, ""),
            second.next_cursor,
            2,
        )
        .expect("第三页");
    assert_eq!(third.actions.len(), 1);
    assert_eq!(third.actions[0].on_date, date(2026, 11, 1));
    assert!(!third.has_more);
}

#[test]
fn schema_v2_upgrade_keeps_existing_actions() {
    let dir = temp_dir("schema-v2");
    std::fs::create_dir_all(&dir).expect("创建测试目录");
    let path = dir.join("data.db");

    {
        let connection = Connection::open(&path).expect("创建旧库");
        connection
            .execute_batch(
                "CREATE TABLE goals (id INTEGER PRIMARY KEY, name TEXT, name_folded TEXT,
                     description TEXT, created_at TEXT, deleted_at TEXT);
                 CREATE TABLE categories (id INTEGER PRIMARY KEY, goal_id INTEGER, name TEXT,
                     name_folded TEXT, created_at TEXT, deleted_at TEXT);
                 CREATE TABLE tasks (id INTEGER PRIMARY KEY, category_id INTEGER, name TEXT,
                     freq_kind TEXT, freq_interval INTEGER, estimated_minutes INTEGER,
                     status TEXT, last_generated_on TEXT, created_at TEXT, deleted_at TEXT);
                 CREATE TABLE actions (id INTEGER PRIMARY KEY, task_id INTEGER, on_date TEXT,
                     kind TEXT, review_level INTEGER, status TEXT, seq INTEGER,
                     created_at TEXT, settled_at TEXT, UNIQUE(task_id, on_date));
                 INSERT INTO goals VALUES (1, '旧目标', '旧目标', NULL, '2026-01-01', NULL);
                 INSERT INTO categories VALUES (1, 1, '旧分类', '旧分类', '2026-01-01', NULL);
                 INSERT INTO tasks VALUES (1, 1, '旧任务', 'daily', 1, NULL, 'active', NULL,
                     '2026-01-01', NULL);
                 INSERT INTO actions VALUES (1, 1, '2026-11-06', 'regular', NULL, 'done',
                     1, '2026-11-06', '2026-11-06');
                 PRAGMA user_version = 2;",
            )
            .expect("写入旧结构");
    }

    let store = Store::open(&path).expect("旧库应能升级");
    let actions = store.actions_on(date(2026, 11, 6)).expect("读取旧行动");
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].id, ActionId(1));
    assert_eq!(actions[0].status, ActionStatus::Done);
    assert_eq!(actions[0].note, None);

    store
        .set_action_note(actions[0].id, "升级后写的备注")
        .expect("升级后应可写备注");
    assert!(
        store
            .action_media(actions[0].id)
            .expect("新表应存在")
            .is_empty()
    );

    // 旧库的其它行不能被升级清空。
    assert_eq!(store.goals().expect("读取目标").len(), 1);
    assert_eq!(store.all_tasks().expect("读取任务").len(), 1);
}
