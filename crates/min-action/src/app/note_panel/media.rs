//! 备注媒体的插入与清理。
//!
//! 媒体先由 [`AttachmentStore`] 复制进 `<数据目录>/attachments/<行动 ID>/`，
//! 再写 `action_media` 记录，最后把 `!audio[...]` 之类的引用插到备注文本里。
//! 取消编辑删除本次新增的记录与文件；保存时清掉正文已不再引用的新增媒体。
//!
//! 媒体既可以从本地文件插入，也可以从 S3 存储中选取对象后下载并落盘；
//! 两条路径最终都会变成当前行动附件目录里的新附件。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::app::rich_content::media_marker;
use crate::attachment::{AttachmentStore, RemoteMediaObject, supported_media_kind};
use crate::common::{IMAGE_MAX_BYTES, MEDIA_MAX_BYTES};
use crate::model::{ActionId, ActionMedia, MediaKind};
use crate::store::Store;

/// 临时下载目录的递增序号，避免并发插入互相覆盖。
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// 一次成功插入的媒体：记录本身与要写进备注的引用标记。
#[derive(Debug)]
pub(crate) struct InsertedMedia {
    /// 已落库的媒体记录。
    pub(crate) media: ActionMedia,
    /// 插入备注正文的引用标记。
    pub(crate) marker: String,
}

/// 复制本地文件进备注附件目录并写库，返回可插入正文的引用。
///
/// 复制成功但写库失败时会删掉刚复制的文件，不留下孤儿附件。
pub(crate) fn insert_media(
    store: &Store,
    attachments: &AttachmentStore,
    action: ActionId,
    source: &Path,
) -> Result<InsertedMedia, String> {
    let kind = MediaKind::from_path(source);
    let stored = attachments
        .store_media(action, source, kind)
        .map_err(|error| error.to_string())?;
    let media = match store.add_action_media(
        action,
        kind,
        &stored.file_name,
        &stored.original_name,
        stored.byte_size,
    ) {
        Ok(media) => media,
        Err(error) => {
            let _ = attachments.remove(action, &stored.file_name);
            return Err(error.to_string());
        }
    };
    Ok(InsertedMedia {
        marker: media_marker(kind, &media.original_name, &media.file_name),
        media,
    })
}

/// 从 S3 存储插入一段媒体：下载到临时文件、校验并复制进附件目录、写库。
///
/// 下载失败或校验失败时不留下附件记录与文件；成功后与本地插入一样，会通知
/// 后端把新附件保存到当前行动的 S3 对象键下。
pub(crate) fn insert_media_from_s3(
    store: &Store,
    attachments: &AttachmentStore,
    action: ActionId,
    object: &RemoteMediaObject,
) -> Result<InsertedMedia, String> {
    let expected_kind = supported_media_kind(Path::new(&object.file_name))
        .ok_or_else(|| format!("不支持的媒体格式：{}", object.file_name))?;
    if expected_kind != object.kind {
        return Err(format!("媒体类型与文件扩展名不一致：{}", object.file_name));
    }
    let limit = match object.kind {
        MediaKind::Image => IMAGE_MAX_BYTES,
        MediaKind::Audio | MediaKind::Video => MEDIA_MAX_BYTES,
    };
    if object.byte_size > limit {
        return Err(format!(
            "S3 对象「{}」超过 {} MiB 的上限",
            object.file_name,
            limit / 1024 / 1024
        ));
    }
    let backend = store
        .attachment_backend()
        .ok_or_else(|| "S3 存储尚未初始化，无法从 S3 插入".to_owned())?;
    let (temp_dir, temp_path) = temp_media_path(object);
    std::fs::create_dir_all(&temp_dir).map_err(|error| format!("创建临时目录失败：{error}"))?;
    let result = (|| -> Result<InsertedMedia, String> {
        if !backend
            .fetch_remote_media(object, &temp_path)
            .map_err(|error| format!("从 S3 读取媒体失败：{error}"))?
        {
            return Err("S3 存储中找不到该对象，可能已被删除".to_owned());
        }
        let stored = attachments
            .store_media_named(action, &temp_path, object.kind, &object.file_name)
            .map_err(|error| error.to_string())?;
        let media = match store.add_action_media(
            action,
            object.kind,
            &stored.file_name,
            &stored.original_name,
            stored.byte_size,
        ) {
            Ok(media) => media,
            Err(error) => {
                let _ = attachments.remove(action, &stored.file_name);
                return Err(error.to_string());
            }
        };
        Ok(InsertedMedia {
            marker: media_marker(media.kind, &media.original_name, &media.file_name),
            media,
        })
    })();
    let _ = std::fs::remove_dir_all(&temp_dir);
    result
}

/// 为一次 S3 下载生成隔离的临时目录与带正确扩展名的临时文件。
fn temp_media_path(object: &RemoteMediaObject) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "ngy-min-action-s3-{}-{}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let name = match Path::new(&object.file_name)
        .extension()
        .and_then(|extension| extension.to_str())
    {
        Some(extension) if !extension.is_empty() => {
            format!("media.{}", extension.to_ascii_lowercase())
        }
        _ => "media".to_owned(),
    };
    (dir.clone(), dir.join(name))
}

/// 取消编辑：删掉本次新增的媒体记录与磁盘文件。
pub(crate) fn discard_media(
    store: &Store,
    attachments: &AttachmentStore,
    action: ActionId,
    inserted: &[InsertedMedia],
) {
    for item in inserted {
        remove_record_and_file(store, attachments, action, &item.media);
    }
}

/// 保存前清理：本次新增但正文已不再引用的媒体，记录与文件一起删掉。
///
/// 返回真正删掉的条数，供调用方记录日志。
pub(crate) fn prune_unreferenced(
    store: &Store,
    attachments: &AttachmentStore,
    action: ActionId,
    inserted: &[InsertedMedia],
    note: &str,
) -> usize {
    let mut removed = 0;
    for item in inserted {
        if note.contains(&item.media.file_name) {
            continue;
        }
        remove_record_and_file(store, attachments, action, &item.media);
        removed += 1;
    }
    removed
}

fn remove_record_and_file(
    store: &Store,
    attachments: &AttachmentStore,
    action: ActionId,
    media: &ActionMedia,
) {
    match store.delete_action_media(media.id) {
        Ok(removed) => {
            if let Err(error) = attachments.remove(action, &removed.file_name) {
                tracing::warn!("删除备注媒体文件失败（记录已移除）：{error}");
            }
        }
        Err(error) => tracing::error!("删除备注媒体记录失败：{error}"),
    }
}
