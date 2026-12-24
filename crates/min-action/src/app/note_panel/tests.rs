//! 备注面板的无头验收：错误文案、媒体插入与清理。
//!
//! 媒体相关用例直接跑「复制文件 + 写库 + 清理」闭环，不依赖 GPU。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::NaiveDate;

use super::media::{discard_media, insert_media, insert_media_from_s3, prune_unreferenced};
use super::{NoteTab, format_note_error, save_note};
use crate::attachment::{
    AttachmentBackend, AttachmentStore, RemoteMediaObject, supported_media_kind,
};
use crate::common::MEDIA_MAX_BYTES;
use crate::model::{ActionId, DomainError, Frequency, MediaKind, TaskDraft};
use crate::store::Store;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ngy-min-action-note-dialog-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn open_store(tag: &str) -> (PathBuf, Store) {
    let dir = temp_dir(tag);
    let store = Store::open(&dir.join("data.db")).expect("应能创建临时数据库");
    (dir, store)
}

fn seed_action(store: &Store) -> ActionId {
    let goal = store.create_goal("学习英语", None).expect("创建目标");
    let category = store.create_category(goal, "口语").expect("创建分类");
    store
        .create_task(
            category,
            TaskDraft {
                name: "每天跟读十分钟".to_owned(),
                frequency: Frequency::Daily,
                estimated_minutes: None,
                description: None,
            },
        )
        .expect("创建任务");
    let actions = store
        .generate_day(
            NaiveDate::from_ymd_opt(2026, 11, 30).expect("测试日期必须合法"),
            5,
        )
        .expect("生成行动");
    actions.first().expect("当天应有行动").id
}

fn write_sample(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, b"sample-bytes").expect("写入示例媒体");
    path
}

/// 内存里的假 S3 后端：只用于验证「列出对象 -> 下载 -> 校验 -> 写库」闭环。
#[derive(Default)]
struct FakeS3Backend {
    objects: Vec<(String, Vec<u8>)>,
    fetched: Mutex<Vec<PathBuf>>,
    stored: Mutex<Vec<(ActionId, String)>>,
    removed: Mutex<Vec<(ActionId, String)>>,
}

impl FakeS3Backend {
    fn with_object(key: &str, bytes: &[u8]) -> Self {
        Self {
            objects: vec![(key.to_owned(), bytes.to_vec())],
            ..Self::default()
        }
    }
}

impl AttachmentBackend for FakeS3Backend {
    fn stored(&self, action: ActionId, file_name: &str) {
        self.stored
            .lock()
            .expect("锁未中毒")
            .push((action, file_name.to_owned()));
    }

    fn removed(&self, action: ActionId, file_name: &str) {
        self.removed
            .lock()
            .expect("锁未中毒")
            .push((action, file_name.to_owned()));
    }

    fn fetch(
        &self,
        _action: ActionId,
        _file_name: &str,
        _local_path: &Path,
    ) -> Result<bool, String> {
        Ok(false)
    }

    fn list_remote_media(&self, kind: MediaKind) -> Result<Vec<RemoteMediaObject>, String> {
        Ok(self
            .objects
            .iter()
            .filter_map(|(key, bytes)| {
                let file_name = key.rsplit('/').next()?.to_owned();
                let found = supported_media_kind(Path::new(&file_name))?;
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
        local_path: &Path,
    ) -> Result<bool, String> {
        let Some((_, bytes)) = self.objects.iter().find(|(key, _)| key == &object.key) else {
            return Ok(false);
        };
        if let Some(parent) = local_path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::fs::write(local_path, bytes).map_err(|error| error.to_string())?;
        self.fetched
            .lock()
            .expect("锁未中毒")
            .push(local_path.to_path_buf());
        Ok(true)
    }
}

#[test]
fn panel_opens_on_note_tab() {
    assert_eq!(
        NoteTab::default(),
        NoteTab::Note,
        "打开面板应默认停在「备注」，任务内容只是方便对照查看"
    );
}

#[test]
fn tabs_are_content_then_note_with_stable_ids() {
    let labels: Vec<&str> = NoteTab::ALL.iter().map(|(_, label, _)| *label).collect();
    assert_eq!(
        labels,
        ["任务内容", "备注"],
        "两个分区按「任务内容、备注」排列"
    );
    for (_, label, id) in NoteTab::ALL {
        assert!(
            id.starts_with("note-tab-"),
            "{label} 的切换按钮要用 note-tab- 前缀的 id，实际为 {id}"
        );
    }
}

#[test]
fn error_text_is_readable() {
    let err = DomainError::InvalidValue {
        field: "备注",
        expected: "不超过 2000 个字符".to_string(),
    };
    let text = format_note_error(&err);
    assert!(text.starts_with("保存失败："), "应带「保存失败」前缀");
    assert!(text.contains("备注"), "应指明是备注字段");
    assert!(text.contains("2000"), "应提示长度上限");
}

#[test]
fn saving_note_writes_text_and_reports_success() {
    let (_dir, store) = open_store("save-ok");
    let action = seed_action(&store);

    save_note(&store, action, "今天练了连读\n").expect("合法备注应写入成功");

    assert_eq!(
        store.action_note(action).expect("读取备注").as_deref(),
        Some("今天练了连读"),
        "保存成功时应把正文写回，并去掉首尾空白"
    );
}

#[test]
fn saving_too_long_note_reports_actionable_error_without_writing() {
    let (_dir, store) = open_store("save-too-long");
    let action = seed_action(&store);
    let note = "长".repeat(2001);

    let message = save_note(&store, action, &note).expect_err("超过上限的备注必须失败");

    assert!(
        message.starts_with("保存失败："),
        "失败要给出「保存失败」提示"
    );
    assert!(message.contains("备注"), "应指明是备注字段：{message}");
    assert!(message.contains("2000"), "应说明长度上限：{message}");
    assert!(
        store.action_note(action).expect("读取备注").is_none(),
        "保存失败时不应写入"
    );
}

#[test]
fn insert_media_copies_file_and_records_row() {
    let (dir, store) = open_store("insert");
    let action = seed_action(&store);
    let attachments = AttachmentStore::new(store.data_dir());
    let source = write_sample(&dir, "录音.mp3");

    let inserted = insert_media(&store, &attachments, action, &source).expect("应能插入音频");

    assert_eq!(inserted.media.kind, MediaKind::Audio);
    assert_eq!(inserted.media.original_name, "录音.mp3");
    assert!(
        inserted.marker.starts_with("!audio[录音.mp3]("),
        "插入的引用必须能被打回富文本解析，实际为 {}",
        inserted.marker
    );
    let path = attachments
        .path(action, &inserted.media.file_name)
        .expect("生成的附件名必须合法");
    assert!(path.exists(), "音频必须复制进附件目录");

    let rows = store.action_media(action).expect("列出备注媒体");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, inserted.media.id);
}

#[test]
fn insert_media_rejects_unsupported_file_without_rows() {
    let (dir, store) = open_store("insert-bad");
    let action = seed_action(&store);
    let attachments = AttachmentStore::new(store.data_dir());
    let source = write_sample(&dir, "笔记.txt");

    let error = insert_media(&store, &attachments, action, &source).expect_err("文本不属于媒体");
    assert!(
        error.contains("不支持") || error.contains("扩展名"),
        "错误应说明格式问题：{error}"
    );
    assert!(store.action_media(action).expect("列出备注媒体").is_empty());
}

#[test]
fn prune_keeps_referenced_media_and_removes_the_rest() {
    let (dir, store) = open_store("prune");
    let action = seed_action(&store);
    let attachments = AttachmentStore::new(store.data_dir());

    let audio_source = write_sample(&dir, "录音.mp3");
    let audio = insert_media(&store, &attachments, action, &audio_source).expect("插入音频");
    let video_source = write_sample(&dir, "演示.mp4");
    let video = insert_media(&store, &attachments, action, &video_source).expect("插入视频");

    let note = format!("今天练了连读\n{}", audio.marker);
    let inserted = vec![audio, video];
    let removed = prune_unreferenced(&store, &attachments, action, &inserted, &note);

    assert_eq!(removed, 1, "只应清理正文里删掉的视频");
    let rows = store.action_media(action).expect("列出备注媒体");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, MediaKind::Audio);
}

#[test]
fn discard_removes_inserted_media_and_files() {
    let (dir, store) = open_store("discard");
    let action = seed_action(&store);
    let attachments = AttachmentStore::new(store.data_dir());
    let source = write_sample(&dir, "录音.mp3");
    let inserted = insert_media(&store, &attachments, action, &source).expect("插入音频");
    let path = attachments
        .path(action, &inserted.media.file_name)
        .expect("生成的附件名必须合法");

    discard_media(&store, &attachments, action, &[inserted]);

    assert!(store.action_media(action).expect("列出备注媒体").is_empty());
    assert!(!path.exists(), "取消后磁盘副本必须删掉");
}

#[test]
fn insert_media_from_s3_downloads_validates_and_records_row() {
    let (_dir, store) = open_store("insert-s3");
    let action = seed_action(&store);
    let backend = Arc::new(FakeS3Backend::with_object(
        "min-action/attachments/9/录音.mp3",
        b"s3-audio-bytes",
    ));
    store.set_attachment_backend(backend.clone());
    let attachments = store.attachment_store();
    let object = RemoteMediaObject {
        key: "min-action/attachments/9/录音.mp3".to_owned(),
        file_name: "录音.mp3".to_owned(),
        byte_size: 14,
        etag: "etag".to_owned(),
        kind: MediaKind::Audio,
    };

    let inserted =
        insert_media_from_s3(&store, &attachments, action, &object).expect("应能从 S3 插入音频");

    assert_eq!(inserted.media.kind, MediaKind::Audio);
    assert_eq!(inserted.media.original_name, "录音.mp3");
    assert!(
        inserted.marker.starts_with("!audio[录音.mp3]("),
        "S3 插入的引用必须能被打回富文本解析，实际为 {}",
        inserted.marker
    );
    let path = attachments
        .path(action, &inserted.media.file_name)
        .expect("生成的附件名必须合法");
    assert_eq!(
        std::fs::read(&path).expect("读取落盘音频"),
        b"s3-audio-bytes",
        "落盘内容应与 S3 对象一致"
    );
    let rows = store.action_media(action).expect("列出备注媒体");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, inserted.media.id);
    assert_eq!(
        backend.stored.lock().expect("锁未中毒").len(),
        1,
        "插入后应通知后端把新附件同步到当前行动的对象键"
    );
    let fetched = backend.fetched.lock().expect("锁未中毒");
    assert!(
        fetched.iter().all(|temp| !temp.exists()),
        "下载用的临时文件应在插入后清理"
    );
}

#[test]
fn insert_media_from_s3_rejects_missing_oversized_and_invalid_objects() {
    let (_dir, store) = open_store("insert-s3-errors");
    let action = seed_action(&store);
    let backend = Arc::new(FakeS3Backend {
        objects: vec![
            (
                "min-action/attachments/9/录音.mp3".to_owned(),
                b"s3-audio-bytes".to_vec(),
            ),
            (
                "min-action/attachments/9/损坏.png".to_owned(),
                b"not-a-png".to_vec(),
            ),
        ],
        ..FakeS3Backend::default()
    });
    store.set_attachment_backend(backend.clone());
    let attachments = store.attachment_store();

    let missing = RemoteMediaObject {
        key: "min-action/attachments/9/不存在.mp3".to_owned(),
        file_name: "不存在.mp3".to_owned(),
        byte_size: 12,
        etag: "etag".to_owned(),
        kind: MediaKind::Audio,
    };
    let error = insert_media_from_s3(&store, &attachments, action, &missing)
        .expect_err("不存在的 S3 对象必须失败");
    assert!(error.contains("找不到"), "应说明对象不存在：{error}");

    let oversized = RemoteMediaObject {
        byte_size: MEDIA_MAX_BYTES + 1,
        ..missing.clone()
    };
    let error = insert_media_from_s3(&store, &attachments, action, &oversized)
        .expect_err("超过上限的 S3 对象必须失败");
    assert!(error.contains("超过"), "应说明超过大小上限：{error}");

    let invalid = RemoteMediaObject {
        key: "min-action/attachments/9/损坏.png".to_owned(),
        file_name: "损坏.png".to_owned(),
        byte_size: 12,
        etag: "etag".to_owned(),
        kind: MediaKind::Image,
    };
    let error = insert_media_from_s3(&store, &attachments, action, &invalid)
        .expect_err("损坏的图片必须在校验阶段被拒绝");
    assert!(
        error.contains("图片") || error.contains("格式") || error.contains("扩展名"),
        "错误应说明图片校验问题：{error}"
    );

    assert!(store.action_media(action).expect("列出备注媒体").is_empty());
    assert_eq!(
        backend.stored.lock().expect("锁未中毒").len(),
        0,
        "失败时不应通知后端上传新附件"
    );
}

#[test]
fn supported_media_kind_matches_attachment_whitelist() {
    assert_eq!(
        supported_media_kind(Path::new("图.PNG")),
        Some(MediaKind::Image)
    );
    assert_eq!(
        supported_media_kind(Path::new("录音.mp3")),
        Some(MediaKind::Audio)
    );
    assert_eq!(
        supported_media_kind(Path::new("演示.mp4")),
        Some(MediaKind::Video)
    );
    assert_eq!(supported_media_kind(Path::new("笔记.txt")), None);
    assert_eq!(supported_media_kind(Path::new("旧视频.avi")), None);
}
