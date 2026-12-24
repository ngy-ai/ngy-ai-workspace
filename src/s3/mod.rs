//! S3 存储支持。
//!
//! 工作台默认使用**内嵌 S3 服务**（本地回环端口，对象键直接映射到本机数据
//! 目录）；在设置页配置远程 S3 后，程序把本地数据同步到远程，随后以远程
//! 为准，本地目录只作为热数据缓存。具体规则见 [`sync`] 模块。

pub mod browser;
pub mod client;
pub mod config;
pub(crate) mod disk;
pub mod embedded;
pub mod sigv4;
pub mod status;
pub mod sync;

pub use browser::S3BrowserView;
pub use client::{ObjectInfo, S3Client, S3Error};
pub use config::{RemoteS3, S3Config};
pub use status::S3UiState;
pub use sync::{DataDirs, Mode, StorageManager, SwitchReport, SyncStatus};

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use ngy_min_action::attachment::{
    AttachmentBackend, RemoteMediaObject, object_key, supported_media_kind,
};
use ngy_min_action::model::{ActionId, MediaKind};
use ngy_min_action::store::Store;

static MANAGER: OnceLock<Arc<StorageManager>> = OnceLock::new();

/// 初始化全局 S3 存储管理器（幂等）。
///
/// 远程模式下会在返回前把远端数据库快照拉到本地缓存，因此应在打开
/// GitHub 收藏库与最小行动库之前调用。
#[must_use]
pub fn init() -> Arc<StorageManager> {
    MANAGER
        .get_or_init(|| StorageManager::load_live(config::config_path(), meta_dir(), true))
        .clone()
}

/// 已初始化的管理器；未初始化时返回 `None`（测试或纯读界面状态时）。
#[must_use]
pub fn manager() -> Option<Arc<StorageManager>> {
    MANAGER.get().cloned()
}

/// 当前同步状态；未初始化时返回默认的内嵌模式状态。
#[must_use]
pub fn status() -> SyncStatus {
    manager().map_or_else(SyncStatus::default, |manager| manager.status())
}

/// 当前配置；未初始化时直接读配置文件（不启动任何服务）。
#[must_use]
pub fn config() -> S3Config {
    manager().map_or_else(config::load_config, |manager| manager.config())
}

/// 启用远程 S3 并触发首次同步。
///
/// # Errors
///
/// 连接、建桶或首次同步失败时返回 [`S3Error`]，原模式保持不变。
pub fn enable_remote(
    remote: RemoteS3,
    bucket: String,
    prefix: String,
) -> Result<SwitchReport, S3Error> {
    init().enable_remote(remote, bucket, prefix)
}

/// 切回内嵌 S3。
///
/// # Errors
///
/// 保存配置或启动内嵌服务失败时返回 [`S3Error`]。
pub fn disable_remote() -> Result<(), S3Error> {
    init().disable_remote()
}

/// 测试远程 S3 连接（不修改配置）。
///
/// # Errors
///
/// 网络错误、认证失败或配置不合法时返回 [`S3Error`]。
pub fn test_remote(remote: RemoteS3, bucket: String) -> Result<String, S3Error> {
    StorageManager::test_remote(&remote, &bucket)
}

/// 请求后台尽快同步一次。
pub fn request_sync() {
    if let Some(manager) = manager() {
        manager.request_sync();
    }
}

/// 退出前尽量把未同步改动推到远端（阻塞，最多几秒）。
pub fn flush() {
    if let Some(manager) = manager() {
        manager.flush();
    }
}

/// 内嵌 S3 的元数据目录（保存 `_sync/…` 等键）。
#[must_use]
pub fn meta_dir() -> PathBuf {
    crate::shared::store::config_dir().join("s3-meta")
}

/// 把 S3 存储后端挂到最小行动的数据层上。
///
/// 之后新增附件会尽快上传到 S3（内嵌模式下本地文件就是 S3 对象），删除附件会
/// 排队移除远端对象，本地缓存缺失时由备注面板从 S3 回源；待办备注里的媒体也
/// 可以从这里列出的 S3 对象中选择插入。未初始化 S3 时不做任何事。
pub fn attach_store_backend(store: &Store) {
    if let Some(manager) = manager() {
        store.set_attachment_backend(attachment_backend(manager));
    }
}

/// 把字节数格式化成紧凑的 KB / MB / GB 文本，供同步状态与磁盘空间提示复用。
pub(crate) fn format_bytes(bytes: u64) -> String {
    const K: f64 = 1024.0;
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let (value, unit) = {
        let kb = bytes as f64 / K;
        if kb < K {
            (kb, "KB")
        } else {
            let mb = kb / K;
            if mb < K { (mb, "MB") } else { (mb / K, "GB") }
        }
    };
    format!("{value:.1} {unit}")
}

/// 为指定管理器构造附件后端（测试或独立管理器使用）。
pub(crate) fn attachment_backend(manager: Arc<StorageManager>) -> Arc<dyn AttachmentBackend> {
    Arc::new(S3AttachmentBackend { manager })
}

/// 附件到 S3 的桥：把附件层的增删与回源请求转给 [`StorageManager`]。
struct S3AttachmentBackend {
    manager: Arc<StorageManager>,
}

impl AttachmentBackend for S3AttachmentBackend {
    fn stored(&self, _action: ActionId, _file_name: &str) {
        // 本地文件写入后立刻唤醒同步线程：远程模式马上上传，内嵌模式由本地映射直接提供。
        self.manager.request_sync();
    }

    fn removed(&self, action: ActionId, file_name: &str) {
        self.manager
            .queue_object_delete(object_key(action, file_name));
    }

    fn fetch(
        &self,
        action: ActionId,
        file_name: &str,
        local_path: &std::path::Path,
    ) -> Result<bool, String> {
        self.manager
            .fetch_object_to(&object_key(action, file_name), local_path)
            .map_err(|error| error.to_string())
    }

    fn list_remote_media(&self, kind: MediaKind) -> Result<Vec<RemoteMediaObject>, String> {
        let objects = self
            .manager
            .list_objects("")
            .map_err(|error| error.to_string())?;
        let mut media = Vec::new();
        for object in objects {
            if object.key.starts_with("_sync/") || object.size == 0 {
                continue;
            }
            let Some(file_name) = object
                .key
                .rsplit('/')
                .next()
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
            else {
                continue;
            };
            let Some(found) = supported_media_kind(std::path::Path::new(&file_name)) else {
                continue;
            };
            if found != kind {
                continue;
            }
            media.push(RemoteMediaObject {
                key: object.key,
                file_name,
                byte_size: object.size,
                etag: object.etag,
                kind: found,
            });
        }
        media.sort_by(|left, right| left.key.cmp(&right.key));
        Ok(media)
    }

    fn fetch_remote_media(
        &self,
        object: &RemoteMediaObject,
        local_path: &std::path::Path,
    ) -> Result<bool, String> {
        if let Some(parent) = local_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("创建临时目录失败：{error}"))?;
        }
        // 内嵌模式下对象就是本机文件，直接复制，避免再走一遍回环 HTTP。
        if let Some(path) = self.manager.embedded_object_path(&object.key) {
            std::fs::copy(&path, local_path)
                .map_err(|error| format!("复制内嵌 S3 对象失败：{error}"))?;
            return Ok(true);
        }
        // 远程模式下，已同步到本机缓存且 ETag 一致的对象直接复用。
        if let Some(path) = self.manager.cached_media_path(&object.key, &object.etag) {
            std::fs::copy(&path, local_path)
                .map_err(|error| format!("复制 S3 本地缓存失败：{error}"))?;
            return Ok(true);
        }
        self.manager
            .download_object_to_file(&object.key, local_path)
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::s3::config::RemoteS3;
    use crate::s3::embedded::{EmbeddedRoots, EmbeddedServer};
    use crate::s3::sync::{DataDirs, StorageManager};
    use ngy_min_action::model::MediaKind;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn attachment_store_round_trips_files_through_remote_s3() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos());
        let root =
            std::env::temp_dir().join(format!("ngy-s3-attachments-{}-{stamp}", std::process::id()));
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(&dirs.min_action).unwrap();
        let remote_root = root.join("remote");
        fs::create_dir_all(remote_root.join("github")).unwrap();
        fs::create_dir_all(remote_root.join("min-action")).unwrap();
        let remote = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: remote_root.join("github"),
                min_action_dir: remote_root.join("min-action"),
                meta_dir: remote_root.join("meta"),
            },
        )
        .unwrap();

        let manager =
            StorageManager::load(root.join("s3.json"), root.join("meta"), dirs.clone(), false);
        manager
            .enable_remote(
                RemoteS3 {
                    endpoint: remote.endpoint().to_string(),
                    region: "us-east-1".to_string(),
                    access_key: "key".to_string(),
                    secret_key: "secret".to_string(),
                    path_style: true,
                },
                "bucket".to_string(),
                String::new(),
            )
            .unwrap();

        let store = Store::open(&dirs.min_action.join("data.db")).unwrap();
        store.set_attachment_backend(attachment_backend(manager.clone()));
        let source = root.join("录音.mp3");
        fs::write(&source, b"audio-bytes").unwrap();
        let attachments = store.attachment_store();
        let stored = attachments
            .store_media(ActionId(7), &source, MediaKind::Audio)
            .expect("应能写入附件");
        manager.flush();
        let remote_object = remote_root
            .join("min-action/attachments/7")
            .join(&stored.file_name);
        assert_eq!(
            fs::read(&remote_object).unwrap(),
            b"audio-bytes",
            "新增附件应上传到 S3 存储"
        );

        // 清掉本地缓存：回源应从 S3 取回文件。
        let local = attachments.path(ActionId(7), &stored.file_name).unwrap();
        fs::remove_file(&local).unwrap();
        assert!(
            attachments
                .fetch(ActionId(7), &stored.file_name, &local)
                .unwrap(),
            "本地缓存缺失时应从 S3 回源"
        );
        assert_eq!(fs::read(&local).unwrap(), b"audio-bytes");

        // 删除附件：本地与远端对象都应移除。
        attachments.remove(ActionId(7), &stored.file_name).unwrap();
        manager.flush();
        assert!(!remote_object.exists(), "删除附件应从 S3 存储移除对应对象");
        assert!(!local.exists());

        manager.stop();
        drop(remote);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn remote_media_lists_supported_objects_and_fetches_them() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "ngy-s3-remote-media-{}-{stamp}",
            std::process::id()
        ));
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(dirs.min_action.join("attachments/7")).unwrap();
        fs::create_dir_all(dirs.min_action.join("task_content/3")).unwrap();
        fs::create_dir_all(&dirs.github).unwrap();
        fs::write(dirs.min_action.join("attachments/7/录音.mp3"), b"audio").unwrap();
        fs::write(dirs.min_action.join("attachments/7/图.png"), b"png").unwrap();
        fs::write(dirs.min_action.join("task_content/3/演示.mp4"), b"video").unwrap();
        fs::write(dirs.min_action.join("attachments/7/笔记.txt"), b"text").unwrap();
        fs::write(dirs.min_action.join("attachments/7/旧.avi"), b"avi").unwrap();

        let manager = StorageManager::load(root.join("s3.json"), root.join("meta"), dirs, false);
        let backend = attachment_backend(manager.clone());

        let audio = backend.list_remote_media(MediaKind::Audio).unwrap();
        assert_eq!(audio.len(), 1, "只列出受支持的音频");
        assert_eq!(audio[0].key, "min-action/attachments/7/录音.mp3");
        assert_eq!(audio[0].file_name, "录音.mp3");
        assert_eq!(audio[0].byte_size, 5);
        assert_eq!(audio[0].kind, MediaKind::Audio);

        let images = backend.list_remote_media(MediaKind::Image).unwrap();
        assert_eq!(images.len(), 1, "只列出受支持的图片");
        assert_eq!(images[0].key, "min-action/attachments/7/图.png");

        let videos = backend.list_remote_media(MediaKind::Video).unwrap();
        assert_eq!(videos.len(), 1, "任务内容里的视频也应出现在可选列表");
        assert_eq!(videos[0].key, "min-action/task_content/3/演示.mp4");

        let destination = root.join("fetched.mp3");
        assert!(
            backend.fetch_remote_media(&audio[0], &destination).unwrap(),
            "应能把 S3 对象复制到临时文件"
        );
        assert_eq!(fs::read(&destination).unwrap(), b"audio");

        let missing = RemoteMediaObject {
            key: "min-action/attachments/7/missing.mp3".to_owned(),
            ..audio[0].clone()
        };
        assert!(
            !backend
                .fetch_remote_media(&missing, &root.join("missing.mp3"))
                .unwrap(),
            "对象不存在时返回 false"
        );

        manager.stop();
        fs::remove_dir_all(&root).ok();
    }
}
