//! 图片附件：格式与大小校验、复制进数据目录、删除副本。
//!
//! 磁盘布局固定为 `<数据目录>/attachments/<行动 ID>/<生成名>`；文件名由程序生成，
//! 用户提供的原始文件名只随数据库行保存，用于展示。
//!
//! 外层工作台通过 [`AttachmentBackend`] 把附件同步到 S3 存储：新增/删除时通知后端，
//! 本地缓存缺失时由后端从 S3 拉回。未注入后端时只读写本地目录。

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use image::ImageFormat;

use crate::common::{IMAGE_MAX_BYTES, IMAGE_MAX_DIMENSION, MEDIA_MAX_BYTES};
use crate::model::{ActionId, MediaKind, TaskId};

/// 支持的扩展名与对应的图片格式。
const SUPPORTED_EXTENSIONS: &[(&str, ImageFormat)] = &[
    ("png", ImageFormat::Png),
    ("jpg", ImageFormat::Jpeg),
    ("jpeg", ImageFormat::Jpeg),
    ("webp", ImageFormat::WebP),
    ("bmp", ImageFormat::Bmp),
];

/// 附件对象在 S3 存储中的键前缀（与工作台 S3 同步层的 `ATTACHMENTS_PREFIX` 一致）。
pub const S3_ATTACHMENT_PREFIX: &str = "min-action/attachments/";

/// 附件对应的 S3 对象键：`min-action/attachments/<行动 ID>/<文件名>`。
#[must_use]
pub fn object_key(action: ActionId, file_name: &str) -> String {
    format!("{S3_ATTACHMENT_PREFIX}{}/{file_name}", action.0)
}

/// S3 存储中可供插入备注的媒体对象。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteMediaObject {
    /// 对象键（已去掉配置前缀）。
    pub key: String,
    /// 对象键最后一段，用作展示名与落库的原始文件名。
    pub file_name: String,
    /// 字节数。
    pub byte_size: u64,
    /// ETag，用于复用本地缓存。
    pub etag: String,
    /// 媒体类型（仅受支持的图片 / 音频 / 视频格式）。
    pub kind: MediaKind,
}

/// 附件对象存储后端：由外层工作台注入（S3 存储层）。
///
/// 实现方需要保证 `Send + Sync`，因为备注面板会在后台任务里调用
/// [`Self::fetch`]、[`Self::list_remote_media`] 与 [`Self::fetch_remote_media`]。
pub trait AttachmentBackend: Send + Sync {
    /// 本地写入了一个附件文件：把它放到 S3 存储中。
    fn stored(&self, action: ActionId, file_name: &str);

    /// 删除了一个附件文件：从 S3 存储中移除对应对象。
    fn removed(&self, action: ActionId, file_name: &str);

    /// 本地缓存缺失时从 S3 拉取到 `local_path`；返回是否取到文件。
    ///
    /// # Errors
    ///
    /// 网络或读写失败时返回可读原因。
    fn fetch(&self, action: ActionId, file_name: &str, local_path: &Path) -> Result<bool, String>;

    /// 列出 S3 存储中可插入备注的媒体对象，只返回与 `kind` 相符的受支持格式。
    ///
    /// 默认实现返回空列表：只支持本地附件的后端无法从 S3 插入。
    ///
    /// # Errors
    ///
    /// 存储尚未启动、网络错误或响应无法解析时返回可读原因。
    fn list_remote_media(&self, kind: MediaKind) -> Result<Vec<RemoteMediaObject>, String> {
        let _ = kind;
        Ok(Vec::new())
    }

    /// 把一个 S3 媒体对象读取到 `local_path`；返回是否取到文件。
    ///
    /// 默认实现返回错误，提示当前后端不支持从 S3 读取媒体。
    ///
    /// # Errors
    ///
    /// 对象下载或写入本地文件失败时返回可读原因。
    fn fetch_remote_media(
        &self,
        object: &RemoteMediaObject,
        local_path: &Path,
    ) -> Result<bool, String> {
        let _ = (object, local_path);
        Err("当前附件后端不支持从 S3 读取媒体".to_owned())
    }
}

/// 附件目录。
#[derive(Clone)]
pub struct AttachmentStore {
    root: PathBuf,
    /// S3 对象存储后端；`None` 表示只读写本地目录（测试或未初始化 S3 时）。
    backend: Option<Arc<dyn AttachmentBackend>>,
}

impl std::fmt::Debug for AttachmentStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AttachmentStore")
            .field("root", &self.root)
            .field("has_backend", &self.backend.is_some())
            .finish()
    }
}

impl AttachmentStore {
    /// 以数据目录为根构造附件目录 `<数据目录>/attachments`。
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        Self {
            root: data_dir.join("attachments"),
            backend: None,
        }
    }

    /// 以数据目录为根构造附件目录，并挂上 S3 对象存储后端。
    #[must_use]
    pub fn with_backend(data_dir: &Path, backend: Option<Arc<dyn AttachmentBackend>>) -> Self {
        Self {
            root: data_dir.join("attachments"),
            backend,
        }
    }

    /// 附件根目录。
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 某条行动的附件目录。
    #[must_use]
    pub fn action_dir(&self, action: ActionId) -> PathBuf {
        self.root.join(action.0.to_string())
    }

    /// 某张附件的绝对路径。
    ///
    /// # Errors
    ///
    /// `file_name` 为空、为 `.` / `..` 或含路径分隔符时返回
    /// [`AttachmentError::InvalidName`]，避免读写逃出附件根目录。
    pub fn path(&self, action: ActionId, file_name: &str) -> Result<PathBuf, AttachmentError> {
        if !is_single_component(file_name) {
            return Err(AttachmentError::InvalidName {
                name: file_name.to_owned(),
            });
        }
        Ok(self.action_dir(action).join(file_name))
    }

    /// 校验一张本地图片并复制进附件目录。
    ///
    /// 等价于 [`AttachmentStore::store_media`] 传 [`MediaKind::Image`]。
    ///
    /// # Errors
    ///
    /// 文件不可读、格式不受支持、超过大小或像素上限、复制失败时返回
    /// [`AttachmentError`]，文案指出文件与修正方式。
    pub fn store(&self, action: ActionId, source: &Path) -> Result<StoredMedia, AttachmentError> {
        self.store_media(action, source, MediaKind::Image)
    }

    /// 校验一段本地媒体（图片/音频/视频）并复制进附件目录。
    ///
    /// 图片走完整解码与像素上限校验，音频/视频只校验扩展名白名单与大小上限；
    /// 任一步失败都不留下副本。
    ///
    /// # Errors
    ///
    /// 文件不可读、类型不受支持、超过大小上限或复制失败时返回 [`AttachmentError`]。
    pub fn store_media(
        &self,
        action: ActionId,
        source: &Path,
        kind: MediaKind,
    ) -> Result<StoredMedia, AttachmentError> {
        let stored = store_into(&self.root, action.0, source, kind, None)
            .map_err(AttachmentError::from_failure)?;
        if let Some(backend) = &self.backend {
            backend.stored(action, &stored.file_name);
        }
        Ok(stored)
    }

    /// 校验一段本地媒体并复制进附件目录，同时指定展示用原始文件名。
    ///
    /// 用于从 S3 插入：临时下载文件的名字由程序生成，展示名应保留对象键最后
    /// 一段的文件名。
    ///
    /// # Errors
    ///
    /// 与 [`AttachmentStore::store_media`] 相同。
    pub fn store_media_named(
        &self,
        action: ActionId,
        source: &Path,
        kind: MediaKind,
        original_name: &str,
    ) -> Result<StoredMedia, AttachmentError> {
        let stored = store_into(&self.root, action.0, source, kind, Some(original_name))
            .map_err(AttachmentError::from_failure)?;
        if let Some(backend) = &self.backend {
            backend.stored(action, &stored.file_name);
        }
        Ok(stored)
    }

    /// 删除一张附件。文件已不存在时视为成功。
    ///
    /// # Errors
    ///
    /// 文件名不合法或删除失败时返回 [`AttachmentError`]。
    pub fn remove(&self, action: ActionId, file_name: &str) -> Result<(), AttachmentError> {
        let path = self.path(action, file_name)?;
        let outcome = match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(AttachmentError::Write {
                path: path.display().to_string(),
                reason: error.to_string(),
            }),
        };
        if outcome.is_ok()
            && let Some(backend) = &self.backend
        {
            backend.removed(action, file_name);
        }
        outcome
    }

    /// 本地缓存缺失时，通过后端从 S3 存储拉取附件到本地路径。
    ///
    /// 没有注入后端时返回 `Ok(false)`，表示无法回源。
    ///
    /// # Errors
    ///
    /// 后端网络或读写失败时返回可读原因。
    pub fn fetch(
        &self,
        action: ActionId,
        file_name: &str,
        local_path: &Path,
    ) -> Result<bool, String> {
        let Some(backend) = &self.backend else {
            return Ok(false);
        };
        backend.fetch(action, file_name, local_path)
    }
}

/// 在校验、复制都失败时使用的内部失败原因，由各附件目录映射成自己的错误类型。
#[derive(Debug)]
enum StoreFailure {
    /// 文件内容不合法。
    Invalid { path: String, reason: String },
    /// 读取源文件失败。
    Read { path: String, reason: String },
    /// 写入目标目录失败。
    Write { path: String, reason: String },
    /// 超过大小上限。
    TooLarge { path: String, limit: u64 },
    /// 扩展名不在白名单或与媒体类型不符。
    Unsupported { path: String, reason: String },
}

/// 校验一段本地媒体并复制进 `<root>/<owner>/`，返回落盘后的元数据。
///
/// 图片走完整解码与像素上限校验；音频/视频只校验大小上限与扩展名白名单。扩展名
/// 必须与 `kind` 相符，避免把视频记成音频而无法正确展示。
fn store_into(
    root: &Path,
    owner: i64,
    source: &Path,
    kind: MediaKind,
    original_name: Option<&str>,
) -> Result<StoredMedia, StoreFailure> {
    let path_text = source.display().to_string();
    let metadata = fs::metadata(source).map_err(|error| StoreFailure::Read {
        path: path_text.clone(),
        reason: error.to_string(),
    })?;
    if !metadata.is_file() {
        return Err(StoreFailure::Invalid {
            path: path_text,
            reason: "不是普通文件".to_owned(),
        });
    }
    let byte_size = metadata.len();
    if byte_size == 0 {
        return Err(StoreFailure::Invalid {
            path: path_text,
            reason: "文件为空".to_owned(),
        });
    }
    let limit = match kind {
        MediaKind::Image => IMAGE_MAX_BYTES,
        MediaKind::Audio | MediaKind::Video => MEDIA_MAX_BYTES,
    };
    if byte_size > limit {
        return Err(StoreFailure::TooLarge {
            path: path_text,
            limit,
        });
    }
    let extension = extension_of(source).ok_or_else(|| StoreFailure::Unsupported {
        path: path_text.clone(),
        reason: format!("缺少扩展名，{}", supported_hint(kind)),
    })?;
    let directory = root.join(owner.to_string());
    fs::create_dir_all(&directory).map_err(|error| StoreFailure::Write {
        path: directory.display().to_string(),
        reason: error.to_string(),
    })?;
    let file_name = generated_name(&directory, &extension);
    let destination = directory.join(&file_name);
    let copied = match kind {
        MediaKind::Image => {
            let expected = SUPPORTED_EXTENSIONS
                .iter()
                .find_map(|(name, format)| (*name == extension).then_some(*format))
                .ok_or_else(|| StoreFailure::Unsupported {
                    path: path_text.clone(),
                    reason: format!("扩展名不受支持，{}", supported_hint(kind)),
                })?;
            copy_validated_image(source, &destination, expected).map_err(|reason| {
                StoreFailure::Invalid {
                    path: path_text,
                    reason,
                }
            })
        }
        MediaKind::Audio | MediaKind::Video => {
            let matches_kind = MEDIA_EXTENSIONS
                .iter()
                .any(|(name, media_kind)| *name == extension && *media_kind == kind);
            if !matches_kind {
                return Err(StoreFailure::Unsupported {
                    path: path_text,
                    reason: format!("扩展名不受支持，{}", supported_hint(kind)),
                });
            }
            copy_new(source, &destination).map_err(|error| StoreFailure::Write {
                path: destination.display().to_string(),
                reason: error.to_string(),
            })
        }
    };
    if let Err(failure) = copied {
        let _ = fs::remove_file(&destination);
        return Err(failure);
    }
    Ok(StoredMedia {
        file_name,
        original_name: original_name
            .map(str::to_owned)
            .or_else(|| {
                source
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
            })
            .unwrap_or_default(),
        byte_size,
    })
}

/// 按扩展名识别可插入备注的媒体类型；不受支持的格式返回 `None`。
///
/// 与 [`AttachmentStore::store_media`] 的校验白名单保持一致，供 S3 对象筛选使用。
#[must_use]
pub fn supported_media_kind(path: &Path) -> Option<MediaKind> {
    let extension = extension_of(path)?;
    if SUPPORTED_EXTENSIONS
        .iter()
        .any(|(name, _)| *name == extension)
    {
        return Some(MediaKind::Image);
    }
    MEDIA_EXTENSIONS
        .iter()
        .find_map(|(name, kind)| (*name == extension).then_some(*kind))
}

/// 媒体类型对应的可读格式说明。
fn supported_hint(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Image => "仅支持 PNG、JPEG、WebP、BMP",
        MediaKind::Audio => "仅支持 mp3/wav/ogg/m4a/flac 音频",
        MediaKind::Video => "仅支持 mp4/webm/mov/mkv 视频",
    }
}

/// 生成不与同目录既有文件冲突的文件名。
fn generated_name(directory: &Path, extension: &str) -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    for attempt in 0..1000 {
        let candidate = format!("{stamp}_{attempt}.{extension}");
        if !directory.join(&candidate).exists() {
            return candidate;
        }
    }
    format!("{stamp}.{extension}")
}

fn extension_of(path: &Path) -> Option<String> {
    path.extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
}

fn is_single_component(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains('/')
        && !value.contains('\\')
        && !value.contains('\0')
}

fn copy_new(source: &Path, destination: &Path) -> io::Result<u64> {
    let mut reader = fs::File::open(source)?;
    let mut writer = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    let written = io::copy(&mut reader, &mut writer)?;
    writer.flush()?;
    Ok(written)
}

/// 备注附件错误。文案指出文件与修正方式。
#[derive(Debug)]
pub enum AttachmentError {
    /// 文件名不合法。
    InvalidName {
        /// 实际文件名。
        name: String,
    },
    /// 文件内容不合法。
    Invalid {
        /// 文件路径。
        path: String,
        /// 原因。
        reason: String,
    },
    /// 读取源文件失败。
    Read {
        /// 文件路径。
        path: String,
        /// 原因。
        reason: String,
    },
    /// 写入附件目录失败。
    Write {
        /// 文件路径。
        path: String,
        /// 原因。
        reason: String,
    },
    /// 超过大小上限。
    TooLarge {
        /// 文件路径。
        path: String,
        /// 允许的最大字节数。
        limit: u64,
    },
    /// 扩展名不在白名单。
    Unsupported {
        /// 文件路径。
        path: String,
        /// 原因。
        reason: String,
    },
}

impl AttachmentError {
    /// 把内部失败原因映射成附件错误。
    fn from_failure(failure: StoreFailure) -> Self {
        match failure {
            StoreFailure::Invalid { path, reason } => AttachmentError::Invalid { path, reason },
            StoreFailure::Read { path, reason } => AttachmentError::Read { path, reason },
            StoreFailure::Write { path, reason } => AttachmentError::Write { path, reason },
            StoreFailure::TooLarge { path, limit } => AttachmentError::TooLarge { path, limit },
            StoreFailure::Unsupported { path, reason } => {
                AttachmentError::Unsupported { path, reason }
            }
        }
    }
}

impl MediaError {
    /// 把内部失败原因映射成媒体错误。
    fn from_failure(failure: StoreFailure) -> Self {
        match failure {
            StoreFailure::Invalid { path, reason } => MediaError::Invalid { path, reason },
            StoreFailure::Read { path, reason } => MediaError::Read { path, reason },
            StoreFailure::Write { path, reason } => MediaError::Write { path, reason },
            StoreFailure::TooLarge { path, limit } => MediaError::TooLarge { path, limit },
            StoreFailure::Unsupported { path, reason } => MediaError::Unsupported { path, reason },
        }
    }
}

impl std::fmt::Display for AttachmentError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AttachmentError::InvalidName { name } => {
                write!(formatter, "附件文件名「{name}」不合法，请重新选择文件")
            }
            AttachmentError::Invalid { path, reason } => {
                write!(formatter, "附件 {path} 不能添加：{reason}")
            }
            AttachmentError::Read { path, reason } => {
                write!(
                    formatter,
                    "无法读取附件 {path}：{reason}，请确认文件仍存在且可读"
                )
            }
            AttachmentError::Write { path, reason } => {
                write!(formatter, "无法复制附件到 {path}：{reason}")
            }
            AttachmentError::TooLarge { path, limit } => {
                write!(
                    formatter,
                    "附件 {path} 超过 {} MiB 的上限",
                    limit / 1024 / 1024
                )
            }
            AttachmentError::Unsupported { path, reason } => {
                write!(formatter, "附件 {path} 不支持：{reason}")
            }
        }
    }
}

impl std::error::Error for AttachmentError {}

/// 任务内容媒体：音频/视频的扩展名白名单，对应其类型。
const MEDIA_EXTENSIONS: &[(&str, MediaKind)] = &[
    ("mp3", MediaKind::Audio),
    ("wav", MediaKind::Audio),
    ("ogg", MediaKind::Audio),
    ("m4a", MediaKind::Audio),
    ("flac", MediaKind::Audio),
    ("mp4", MediaKind::Video),
    ("webm", MediaKind::Video),
    ("mov", MediaKind::Video),
    ("mkv", MediaKind::Video),
];

/// 校验源文件是合法图片（解码 + 尺寸上限）并复制到目标，返回写入字节数。
///
/// 把报错收敛成一句可读 `reason`，由调用方套上自己的错误类型；复制失败或字节数对不上
/// 都视为失败，不留下副本。
fn copy_validated_image(
    source: &Path,
    destination: &Path,
    expected: ImageFormat,
) -> Result<u64, String> {
    let reader = image::ImageReader::open(source)
        .map_err(|error| format!("无法读取图片：{error}"))?
        .with_guessed_format()
        .map_err(|error| format!("无法识别图片格式：{error}"))?;
    let detected = reader
        .format()
        .ok_or_else(|| "无法从内容判断图片格式".to_owned())?;
    if detected != expected {
        return Err("扩展名与实际内容不一致".to_owned());
    }
    let (width, height) = reader
        .into_dimensions()
        .map_err(|error| format!("无法读取图片尺寸：{error}"))?;
    if width > IMAGE_MAX_DIMENSION || height > IMAGE_MAX_DIMENSION {
        return Err(format!(
            "尺寸 {width}×{height} 超过 {IMAGE_MAX_DIMENSION} 像素上限"
        ));
    }
    // 完整解码一次，确保文件没有截断或损坏；解码失败不落盘。
    image::ImageReader::open(source)
        .map_err(|error| format!("无法读取图片：{error}"))?
        .with_guessed_format()
        .map_err(|error| format!("无法识别图片格式：{error}"))?
        .decode()
        .map_err(|error| format!("图片数据损坏：{error}"))?;
    copy_new(source, destination).map_err(|error| format!("复制失败：{error}"))
}

/// 已复制进数据目录的媒体附件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMedia {
    /// 数据目录内的文件名。
    pub file_name: String,
    /// 用户原始文件名。
    pub original_name: String,
    /// 文件字节数。
    pub byte_size: u64,
}

/// 任务内容媒体附件目录。
#[derive(Debug, Clone)]
pub struct MediaStore {
    root: PathBuf,
}

impl MediaStore {
    /// 以数据目录为根构造媒体目录 `<数据目录>/task_content`。
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        Self {
            root: data_dir.join("task_content"),
        }
    }

    /// 媒体根目录。
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 某段附件的绝对路径。
    ///
    /// # Errors
    ///
    /// `file_name` 为空、为 `.` / `..` 或含路径分隔符时返回
    /// [`MediaError::InvalidName`]，避免读写逃出媒体根目录。
    pub fn path(&self, owner: TaskId, file_name: &str) -> Result<PathBuf, MediaError> {
        if !is_single_component(file_name) {
            return Err(MediaError::InvalidName {
                name: file_name.to_owned(),
            });
        }
        Ok(self.root.join(owner.0.to_string()).join(file_name))
    }

    /// 校验一个本地媒体文件并复制进媒体目录。
    ///
    /// 图片走完整解码校验；音频/视频只做扩展名白名单与大小上限。任一步失败都不留下副本。
    ///
    /// # Errors
    ///
    /// 文件不可读、类型不受支持、超过大小上限或复制失败时返回 [`MediaError`]，文案指出
    /// 文件与修正方式。
    pub fn store(
        &self,
        owner: TaskId,
        source: &Path,
        kind: MediaKind,
    ) -> Result<StoredMedia, MediaError> {
        store_into(&self.root, owner.0, source, kind, None).map_err(MediaError::from_failure)
    }

    /// 删除一段附件。文件已不存在时视为成功。
    ///
    /// # Errors
    ///
    /// 文件名不合法或删除失败时返回 [`MediaError`]。
    pub fn remove(&self, owner: TaskId, file_name: &str) -> Result<(), MediaError> {
        let path = self.path(owner, file_name)?;
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(MediaError::Write {
                path: path.display().to_string(),
                reason: error.to_string(),
            }),
        }
    }
}

/// 媒体附件错误。文案指出文件与修正方式。
#[derive(Debug)]
pub enum MediaError {
    /// 文件名不合法。
    InvalidName {
        /// 实际文件名。
        name: String,
    },
    /// 文件内容不合法。
    Invalid {
        /// 文件路径。
        path: String,
        /// 原因。
        reason: String,
    },
    /// 读取源文件失败。
    Read {
        /// 文件路径。
        path: String,
        /// 原因。
        reason: String,
    },
    /// 写入媒体目录失败。
    Write {
        /// 文件路径。
        path: String,
        /// 原因。
        reason: String,
    },
    /// 超过大小上限。
    TooLarge {
        /// 文件路径。
        path: String,
        /// 允许的最大字节数。
        limit: u64,
    },
    /// 扩展名不在白名单。
    Unsupported {
        /// 文件路径。
        path: String,
        /// 原因。
        reason: String,
    },
}

impl std::fmt::Display for MediaError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MediaError::InvalidName { name } => {
                write!(formatter, "媒体文件名「{name}」不合法，请重新选择文件")
            }
            MediaError::Invalid { path, reason } => {
                write!(formatter, "媒体 {path} 不能添加：{reason}")
            }
            MediaError::Read { path, reason } => {
                write!(
                    formatter,
                    "无法读取媒体 {path}：{reason}，请确认文件仍存在且可读"
                )
            }
            MediaError::Write { path, reason } => {
                write!(formatter, "无法复制媒体到 {path}：{reason}")
            }
            MediaError::TooLarge { path, limit } => {
                write!(
                    formatter,
                    "媒体 {path} 超过 {} MiB 的上限",
                    limit / 1024 / 1024
                )
            }
            MediaError::Unsupported { path, reason } => {
                write!(formatter, "媒体 {path} 不支持：{reason}")
            }
        }
    }
}

impl std::error::Error for MediaError {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct RecordingBackend {
        stored: Mutex<Vec<(i64, String)>>,
        removed: Mutex<Vec<(i64, String)>>,
        fetch_result: Mutex<Option<bool>>,
        fetched: Mutex<Vec<(i64, String, PathBuf)>>,
    }

    impl AttachmentBackend for RecordingBackend {
        fn stored(&self, action: ActionId, file_name: &str) {
            self.stored
                .lock()
                .unwrap()
                .push((action.0, file_name.to_owned()));
        }

        fn removed(&self, action: ActionId, file_name: &str) {
            self.removed
                .lock()
                .unwrap()
                .push((action.0, file_name.to_owned()));
        }

        fn fetch(
            &self,
            action: ActionId,
            file_name: &str,
            local_path: &Path,
        ) -> Result<bool, String> {
            self.fetched.lock().unwrap().push((
                action.0,
                file_name.to_owned(),
                local_path.to_path_buf(),
            ));
            Ok(self.fetch_result.lock().unwrap().unwrap_or(false))
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ngy-min-action-attachment-backend-{}-{tag}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn object_key_uses_the_shared_s3_layout() {
        assert_eq!(
            object_key(ActionId(7), "1700000000_0.png"),
            "min-action/attachments/7/1700000000_0.png"
        );
    }

    #[test]
    fn backend_is_notified_on_store_and_remove_and_can_fetch() {
        let dir = temp_dir("notify");
        let source = dir.join("录音.mp3");
        fs::write(&source, b"audio-bytes").unwrap();
        let backend = Arc::new(RecordingBackend::default());
        let attachments = AttachmentStore::with_backend(
            &dir,
            Some(backend.clone() as Arc<dyn AttachmentBackend>),
        );

        let stored = attachments
            .store_media(ActionId(3), &source, MediaKind::Audio)
            .expect("应能存入附件");
        assert_eq!(
            backend.stored.lock().unwrap().as_slice(),
            &[(3, stored.file_name.clone())],
            "新增附件后应通知后端上传"
        );

        let path = attachments.path(ActionId(3), &stored.file_name).unwrap();
        assert!(path.is_file());
        attachments.remove(ActionId(3), &stored.file_name).unwrap();
        assert!(!path.exists());
        assert_eq!(
            backend.removed.lock().unwrap().as_slice(),
            &[(3, stored.file_name.clone())],
            "删除附件后应通知后端移除对象"
        );

        *backend.fetch_result.lock().unwrap() = Some(true);
        assert_eq!(
            attachments
                .fetch(ActionId(3), &stored.file_name, &path)
                .unwrap(),
            true
        );
        assert_eq!(
            backend.fetched.lock().unwrap().as_slice(),
            &[(3, stored.file_name.clone(), path.clone())],
            "本地缓存缺失时应能按对象键回源"
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn local_only_store_keeps_working_without_backend() {
        let dir = temp_dir("local");
        let source = dir.join("录音.mp3");
        fs::write(&source, b"audio-bytes").unwrap();
        let attachments = AttachmentStore::new(&dir);
        let stored = attachments
            .store_media(ActionId(1), &source, MediaKind::Audio)
            .expect("无后端时仍应写入本地目录");
        assert!(
            attachments
                .path(ActionId(1), &stored.file_name)
                .unwrap()
                .is_file()
        );
        attachments.remove(ActionId(1), &stored.file_name).unwrap();
        fs::remove_dir_all(&dir).ok();
    }
}
