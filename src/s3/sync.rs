//! S3 存储管理器与同步逻辑。
//!
//! 两种模式：
//!
//! - **内嵌 S3**（未配置远程）：内嵌服务把对象键直接映射到本机数据目录，
//!   不复制文件，本地数据就是 S3 存储。
//! - **远程 S3**：远程是权威数据源，本机数据目录只作为热数据缓存。
//!   首次启用远程且远端为空时，把本地数据（数据库快照 + 附件）上传到远程；
//!   远端已有数据时以远端为准。运行期间定时做三方合并（上次同步状态、
//!   本地、远端），冲突一律以远端为准。
//!
//! 数据库（SQLite）不能直接放在对象存储上随机写：本地始终保留可写的 SQLite
//! 文件，同步时用 SQLite 在线备份 API 生成一致性快照再上传；启动时在打开
//! 数据库之前把远端快照下载并校验后替换本地缓存。

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, UNIX_EPOCH};

use chrono::{Local, SecondsFormat};
use md5::{Digest as _, Md5};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::s3::client::{ObjectInfo, S3Client, S3Error};
use crate::s3::config::{ConfigError, RemoteS3, S3Config, load_config_from, save_config_to};
use crate::s3::embedded::{EmbeddedRoots, EmbeddedServer};

/// GitHub 收藏数据库在 S3 中的键。
pub const KEY_GITHUB_DB: &str = "github/library.db";
/// 最小行动数据库在 S3 中的键。
pub const KEY_MIN_ACTION_DB: &str = "min-action/data.db";
/// 附件对象前缀。
pub const ATTACHMENTS_PREFIX: &str = ngy_min_action::attachment::S3_ATTACHMENT_PREFIX;
/// 任务内容媒体对象前缀。
pub const TASK_CONTENT_PREFIX: &str = "min-action/task_content/";
/// 首次同步完成标记。
const KEY_MARKER: &str = "_sync/initialized";
/// 默认同步周期。
const SYNC_INTERVAL: Duration = Duration::from_secs(10);
/// 启动时拉取数据库快照的超时（只涉及小文件）。
const STARTUP_TIMEOUT: Duration = Duration::from_secs(10);
/// 后台同步超时：附件/视频可能很大，给足传输时间。
const SYNC_TIMEOUT: Duration = Duration::from_secs(180);
/// 切换远程/内嵌时首次同步的超时。
const SWITCH_TIMEOUT: Duration = Duration::from_secs(180);
/// 退出前最后一次同步的超时。
const FLUSH_TIMEOUT: Duration = Duration::from_secs(4);
/// 测试连接超时。
const TEST_TIMEOUT: Duration = Duration::from_secs(10);
/// 浏览面板列举与预览读取的超时。
const BROWSE_TIMEOUT: Duration = Duration::from_secs(20);
/// 状态文件（记录上次同步成功的本地签名与远端 ETag）。
const STATE_FILE: &str = "s3-state.json";
/// 切换回内嵌 S3 时给临时文件与文件系统元数据预留的安全余量。
const SWITCH_SPACE_MARGIN: u64 = 16 * 1024 * 1024;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// 工作台的两处数据目录。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataDirs {
    /// GitHub 收藏数据目录。
    pub github: PathBuf,
    /// 最小行动数据目录。
    pub min_action: PathBuf,
}

impl DataDirs {
    /// 当前生效的数据目录（跟随用户设置的位置迁移）。
    #[must_use]
    pub fn current() -> Self {
        Self {
            github: crate::shared::store::data_dir(),
            min_action: ngy_min_action::config::Bootstrap::system().data_dir(),
        }
    }
}

/// 当前存储模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 未配置远程，使用内嵌 S3 服务。
    Embedded,
    /// 已配置远程 S3，远程为权威，本地为缓存。
    Remote,
}

/// 供设置页展示的同步状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncStatus {
    /// 当前模式。
    pub mode: Mode,
    /// 内嵌 S3 服务端点（仅内嵌模式有值）。
    pub embedded_endpoint: Option<String>,
    /// 远程 S3 端点（仅远程模式有值）。
    pub remote_endpoint: Option<String>,
    /// 桶名。
    pub bucket: String,
    /// 前缀。
    pub prefix: String,
    /// 上次同步时间（本地时间文本）。
    pub last_sync: Option<String>,
    /// 最近一次同步错误。
    pub last_error: Option<String>,
    /// 远端数据库已变化，需要重启应用才能生效。
    pub pending_restart: bool,
    /// 是否正在同步。
    pub syncing: bool,
    /// 最近一次操作或同步的摘要，供状态栏「同步明细」展示。
    pub last_summary: Option<String>,
}

impl Default for SyncStatus {
    fn default() -> Self {
        Self {
            mode: Mode::Embedded,
            embedded_endpoint: None,
            remote_endpoint: None,
            bucket: S3Config::default().bucket,
            prefix: String::new(),
            last_sync: None,
            last_error: None,
            pending_restart: false,
            syncing: false,
            last_summary: None,
        }
    }
}

/// 切换远程 S3 的结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitchReport {
    /// 上传到远程的对象数。
    pub uploaded: usize,
    /// 从远程拉取到本地的对象数。
    pub downloaded: usize,
    /// 远端已有不同版本的数据库，需要重启后生效。
    pub restart_required: bool,
}

/// 单个文件的本地签名（大小 + 修改时间）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct FileSig {
    size: u64,
    mtime_ns: u64,
}

/// 一次成功同步后的记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct SyncedEntry {
    size: u64,
    mtime_ns: u64,
    etag: String,
}

impl SyncedEntry {
    fn new(sig: FileSig, etag: String) -> Self {
        Self {
            size: sig.size,
            mtime_ns: sig.mtime_ns,
            etag,
        }
    }

    fn sig(&self) -> FileSig {
        FileSig {
            size: self.size,
            mtime_ns: self.mtime_ns,
        }
    }
}

/// 持久化的同步状态。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct PersistedState {
    /// 上次同步对应的远端标识（地址 + 桶 + 前缀）；换远端时旧状态作废。
    remote_id: Option<String>,
    db: HashMap<String, SyncedEntry>,
    attachments: HashMap<String, SyncedEntry>,
}

fn remote_id(config: &S3Config) -> Option<String> {
    config.remote.as_ref().map(|remote| {
        format!(
            "{}|{}|{}",
            remote.endpoint,
            config.bucket,
            config.prefix_root()
        )
    })
}

struct Inner {
    config: S3Config,
    dirs: DataDirs,
    embedded: Option<EmbeddedServer>,
    client: Option<S3Client>,
    status: SyncStatus,
    state: PersistedState,
    last_dirs: Option<DataDirs>,
    /// 已排队等待从远端删除的对象键（附件删除后由后台同步线程执行）。
    pending_deletes: BTreeSet<String>,
}

/// S3 存储管理器：持有当前模式、内嵌服务、远程客户端与同步状态。
pub struct StorageManager {
    config_path: PathBuf,
    state_path: PathBuf,
    meta_dir: PathBuf,
    /// 是否跟随用户当前的数据位置设置（正式运行时为真，测试注入目录时为假）。
    follow_current: bool,
    inner: Mutex<Inner>,
    sync_lock: Mutex<()>,
    wake: AtomicBool,
    shutdown: AtomicBool,
    background: Mutex<Option<JoinHandle<()>>>,
    #[cfg(test)]
    space_override: Mutex<Option<u64>>,
}

impl std::fmt::Debug for StorageManager {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StorageManager")
            .field("config_path", &self.config_path)
            .field("status", &self.status())
            .finish()
    }
}

impl StorageManager {
    /// 加载配置并初始化存储层。
    ///
    /// `spawn_background` 为真时启动后台同步线程（正式运行用）；测试可传假，
    /// 由测试显式调用同步方法。
    #[must_use]
    pub fn load(
        config_path: PathBuf,
        meta_dir: PathBuf,
        dirs: DataDirs,
        spawn_background: bool,
    ) -> Arc<Self> {
        Self::load_inner(config_path, meta_dir, dirs, spawn_background, false)
    }

    /// 正式运行入口：数据目录跟随用户设置，并在后台定时同步。
    #[must_use]
    pub fn load_live(config_path: PathBuf, meta_dir: PathBuf, spawn_background: bool) -> Arc<Self> {
        Self::load_inner(
            config_path,
            meta_dir,
            DataDirs::current(),
            spawn_background,
            true,
        )
    }

    fn load_inner(
        config_path: PathBuf,
        meta_dir: PathBuf,
        dirs: DataDirs,
        spawn_background: bool,
        follow_current: bool,
    ) -> Arc<Self> {
        let raw = load_config_from(&config_path);
        let mut startup_error = None;
        let config = match raw.normalized() {
            Ok(config) => config,
            Err(error) => {
                startup_error = Some(format!("S3 配置无效，已回退内嵌 S3：{error}"));
                S3Config::default()
            }
        };
        let state_path = config_path.with_file_name(STATE_FILE);
        let state = load_state(&state_path);
        let mut status = SyncStatus {
            mode: if config.is_remote() {
                Mode::Remote
            } else {
                Mode::Embedded
            },
            remote_endpoint: config.remote.as_ref().map(|remote| remote.endpoint.clone()),
            bucket: config.bucket.clone(),
            prefix: config.prefix.clone(),
            last_error: startup_error,
            ..SyncStatus::default()
        };
        if config.remote.is_none() {
            status.mode = Mode::Embedded;
        }
        let manager = Arc::new(Self {
            config_path,
            state_path,
            meta_dir,
            follow_current,
            inner: Mutex::new(Inner {
                config: config.clone(),
                dirs: dirs.clone(),
                embedded: None,
                client: None,
                status,
                state,
                last_dirs: None,
                pending_deletes: BTreeSet::new(),
            }),
            sync_lock: Mutex::new(()),
            wake: AtomicBool::new(false),
            shutdown: AtomicBool::new(false),
            background: Mutex::new(None),
            #[cfg(test)]
            space_override: Mutex::new(None),
        });
        manager.initialize();
        if spawn_background {
            manager.spawn_background();
        }
        manager
    }

    /// 当前配置。
    #[must_use]
    pub fn config(&self) -> S3Config {
        self.guard().config.clone()
    }

    /// 当前状态。
    #[must_use]
    pub fn status(&self) -> SyncStatus {
        self.guard().status.clone()
    }

    /// 请求尽快做一次同步（后台线程会处理）。
    pub fn request_sync(&self) {
        self.wake.store(true, Ordering::SeqCst);
    }

    /// 排队删除一个 S3 对象：后台同步线程会先删除远端对象，再做对账。
    ///
    /// 内嵌模式下对象就是本地文件，删除文件即删除对象，这里直接忽略。
    pub fn queue_object_delete(&self, key: String) {
        {
            let mut inner = self.guard();
            if inner.config.remote.is_none() {
                return;
            }
            inner.pending_deletes.insert(key);
        }
        self.request_sync();
    }

    /// 本地缓存缺失时，把对象从 S3 拉回本地缓存；返回是否取到文件。
    ///
    /// 远程模式按当前配置前缀读取远端对象，内嵌模式走回环服务；取回后写入同步
    /// 状态，避免下一轮对账把刚拉回的文件当成“本地新增”再次上传。
    ///
    /// # Errors
    ///
    /// 存储尚未启动、网络错误或写入缓存失败时返回 [`S3Error`]。
    pub fn fetch_object_to(&self, key: &str, path: &Path) -> Result<bool, S3Error> {
        if path.is_file() {
            return Ok(true);
        }
        let (config, embedded_endpoint) = {
            let inner = self.guard();
            (
                inner.config.clone(),
                inner
                    .embedded
                    .as_ref()
                    .map(|server| server.endpoint().to_string()),
            )
        };
        let client = if config.remote.is_some() {
            S3Client::for_remote(&config, SYNC_TIMEOUT)?
        } else {
            let endpoint = embedded_endpoint
                .ok_or_else(|| S3Error::Config("内嵌 S3 服务尚未启动".to_string()))?;
            S3Client::from_parts(
                &endpoint,
                "us-east-1",
                &config.bucket,
                "embedded",
                "embedded",
                true,
                "",
                BROWSE_TIMEOUT,
            )?
        };
        let Some(bytes) = client.get_object(key)? else {
            return Ok(false);
        };
        write_atomic(path, &bytes)
            .map_err(|error| S3Error::Config(format!("写入附件缓存失败：{error}")))?;
        let etag = client.head_object(key)?.map(|info| info.etag);
        {
            let mut inner = self.guard();
            inner.pending_deletes.remove(key);
            if let Some(etag) = etag {
                inner
                    .state
                    .attachments
                    .insert(key.to_string(), SyncedEntry::new(file_sig(path), etag));
            }
        }
        self.persist_state();
        Ok(true)
    }

    /// 停止后台线程并关闭内嵌服务。
    pub fn stop(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.wake.store(true, Ordering::SeqCst);
        if let Some(join) = self.background.lock().unwrap().take() {
            let _ = join.join();
        }
        if let Some(mut server) = self.guard().embedded.take() {
            server.shutdown();
        }
    }

    /// 退出前尽量把未同步的改动推上去（阻塞，最多几秒）。
    pub fn flush(&self) {
        let inner = self.guard();
        if inner.config.remote.is_none() {
            return;
        }
        let config = inner.config.clone();
        let dirs = self.current_dirs(&inner);
        drop(inner);
        let Ok(client) = S3Client::for_remote(&config, FLUSH_TIMEOUT) else {
            return;
        };
        let _ = self.sync_remote(&client, &dirs);
    }

    /// 构造用于浏览的 S3 客户端。
    ///
    /// 远程模式按当前配置直连远端；内嵌模式连接本机回环服务，且不套用配置前缀
    /// （内嵌服务的对象键就是本机数据目录的相对路径）。
    fn browse_client(&self) -> Result<S3Client, S3Error> {
        self.browse_client_with_timeout(BROWSE_TIMEOUT)
    }

    fn browse_client_with_timeout(&self, timeout: Duration) -> Result<S3Client, S3Error> {
        let (config, embedded_endpoint) = {
            let inner = self.guard();
            (
                inner.config.clone(),
                inner
                    .embedded
                    .as_ref()
                    .map(|server| server.endpoint().to_string()),
            )
        };
        if config.remote.is_some() {
            S3Client::for_remote(&config, timeout)
        } else {
            let endpoint = embedded_endpoint
                .ok_or_else(|| S3Error::Config("内嵌 S3 服务尚未启动".to_string()))?;
            S3Client::from_parts(
                &endpoint,
                "us-east-1",
                &config.bucket,
                "embedded",
                "embedded",
                true,
                "",
                timeout,
            )
        }
    }

    /// 内嵌模式下对象直接映射到本机文件；远程模式、非法键或文件不存在时返回 `None`。
    ///
    /// 供 S3 浏览页预览音频 / 视频时直接读取本机文件，避免把大文件再复制一份。
    #[must_use]
    pub fn embedded_object_path(&self, key: &str) -> Option<PathBuf> {
        let inner = self.guard();
        if inner.config.remote.is_some() {
            return None;
        }
        let dirs = self.current_dirs(&inner);
        let roots = EmbeddedRoots {
            github_dir: dirs.github,
            min_action_dir: dirs.min_action,
            meta_dir: self.meta_dir.clone(),
        };
        let path = crate::s3::embedded::resolve_key(&roots, key)?;
        path.is_file().then_some(path)
    }

    /// 远程模式下，对象若已同步到本机附件缓存且 ETag 一致，返回本地路径。
    ///
    /// 供 S3 浏览页直接播放已缓存的附件 / 任务媒体，避免重复下载大文件；
    /// 未缓存、ETag 不一致或文件已变化时返回 `None`。
    #[must_use]
    pub fn cached_media_path(&self, key: &str, etag: &str) -> Option<PathBuf> {
        if etag.is_empty() {
            return None;
        }
        let inner = self.guard();
        if inner.config.remote.is_none() {
            return None;
        }
        let dirs = self.current_dirs(&inner);
        let path = local_attachment_path(&dirs, key)?;
        let entry = inner.state.attachments.get(key)?;
        (entry.etag == etag && file_sig(&path) == entry.sig() && path.is_file()).then_some(path)
    }

    /// 列出当前存储中匹配 `prefix` 的对象（键已去掉配置前缀）。
    ///
    /// # Errors
    ///
    /// 存储尚未启动、网络错误或响应无法解析时返回 [`S3Error`]。
    pub fn list_objects(&self, prefix: &str) -> Result<Vec<ObjectInfo>, S3Error> {
        self.browse_client()?.list_objects(prefix)
    }

    /// 读取完整对象；对象不存在返回 `None`。
    ///
    /// # Errors
    ///
    /// 存储尚未启动、网络错误或服务端拒绝读取时返回 [`S3Error`]。
    pub fn get_object(&self, key: &str) -> Result<Option<Vec<u8>>, S3Error> {
        // 浏览页也会用这里下载视频等大对象，给足传输时间。
        self.browse_client_with_timeout(SYNC_TIMEOUT)?
            .get_object(key)
    }

    /// 把对象流式下载到本地文件；目标已存在时直接返回 `true`。
    ///
    /// 供 S3 浏览页按需下载大音频 / 视频，避免把整段内容读进内存。
    ///
    /// # Errors
    ///
    /// 存储尚未启动、网络错误、服务端拒绝读取或写入本地文件失败时返回 [`S3Error`]。
    pub fn download_object_to_file(&self, key: &str, path: &Path) -> Result<bool, S3Error> {
        self.browse_client_with_timeout(SYNC_TIMEOUT)?
            .get_object_to_file(key, path)
    }

    /// 读取对象开头的 `max_bytes` 字节；对象不存在返回 `None`。
    ///
    /// # Errors
    ///
    /// 存储尚未启动、网络错误或服务端拒绝读取时返回 [`S3Error`]。
    pub fn get_object_prefix(
        &self,
        key: &str,
        max_bytes: usize,
    ) -> Result<Option<Vec<u8>>, S3Error> {
        self.browse_client()?.get_object_prefix(key, max_bytes)
    }

    /// 测试远程连接并返回一句可读结果。
    ///
    /// # Errors
    ///
    /// 网络错误、认证失败或桶不存在时返回 [`S3Error`]。
    pub fn test_remote(remote: &RemoteS3, bucket: &str) -> Result<String, S3Error> {
        let config = S3Config {
            remote: Some(remote.clone()),
            bucket: bucket.to_string(),
            prefix: String::new(),
        }
        .normalized()
        .map_err(|error| S3Error::Config(error.to_string()))?;
        let client = S3Client::for_remote(&config, TEST_TIMEOUT)?;
        if client.head_bucket()? {
            let objects = client.list_objects("")?;
            Ok(format!(
                "连接成功：桶 {} 可用，现有 {} 个对象",
                client.bucket(),
                objects.len()
            ))
        } else {
            Ok(format!(
                "连接成功：桶 {} 尚不存在，启用时会自动创建",
                client.bucket()
            ))
        }
    }

    /// 启用远程 S3。
    ///
    /// 远端为空（或没有本应用数据）时先把本地数据同步上去；远端已有数据时
    /// 以远端为准。切换完成后远程为权威，本地目录为热数据缓存。
    ///
    /// # Errors
    ///
    /// 配置不合法、连接失败、桶创建失败或首次同步失败时返回 [`S3Error`]，
    /// 此时保持原有模式不变。
    pub fn enable_remote(
        &self,
        remote: RemoteS3,
        bucket: String,
        prefix: String,
    ) -> Result<SwitchReport, S3Error> {
        let config = S3Config {
            remote: Some(remote),
            bucket,
            prefix,
        }
        .normalized();
        let config = match config {
            Ok(config) => config,
            Err(error) => {
                let error = S3Error::Config(error.to_string());
                let mut inner = self.guard();
                inner.status.syncing = false;
                inner.status.last_error = Some(error.to_string());
                return Err(error);
            }
        };
        {
            let mut inner = self.guard();
            inner.status.syncing = true;
            inner.status.last_error = None;
        }
        let result = self.enable_remote_normalized(config);
        if let Err(error) = &result {
            let mut inner = self.guard();
            inner.status.syncing = false;
            inner.status.last_error = Some(error.to_string());
        }
        result
    }

    fn enable_remote_normalized(&self, config: S3Config) -> Result<SwitchReport, S3Error> {
        let client = S3Client::for_remote(&config, SWITCH_TIMEOUT)?;
        if !client.head_bucket()? {
            client.create_bucket()?;
        }
        let remote_objects = client.list_objects("")?;
        let remote_has_data = remote_objects.iter().any(|object| {
            object.key == KEY_GITHUB_DB
                || object.key == KEY_MIN_ACTION_DB
                || object.key.starts_with(ATTACHMENTS_PREFIX)
                || object.key.starts_with(TASK_CONTENT_PREFIX)
        });
        let dirs = {
            let inner = self.guard();
            self.current_dirs(&inner)
        };
        let mut report = SwitchReport {
            uploaded: 0,
            downloaded: 0,
            restart_required: false,
        };

        if !remote_has_data {
            // 远端没有本应用数据：把本地数据（本地 S3 存储）同步上去。
            report.uploaded = self.seed_remote(&client, &dirs, remote_id(&config))?;
            self.save_config(&config)?;
            let mut inner = self.guard();
            inner.config = config.clone();
            inner.client = Some(client);
            inner.status = SyncStatus {
                mode: Mode::Remote,
                embedded_endpoint: None,
                remote_endpoint: Some(
                    config
                        .remote
                        .as_ref()
                        .map(|remote| remote.endpoint.clone())
                        .unwrap_or_default(),
                ),
                bucket: config.bucket.clone(),
                prefix: config.prefix.clone(),
                last_sync: Some(now_text()),
                last_error: None,
                pending_restart: false,
                syncing: false,
                last_summary: Some(format!(
                    "已把本地数据同步到远程 S3（{} 个对象）",
                    report.uploaded
                )),
            };
            if let Some(mut server) = inner.embedded.take() {
                server.shutdown();
            }
            inner.dirs = dirs.clone();
            inner.last_dirs = Some(dirs);
            drop(inner);
            self.request_sync();
            return Ok(report);
        }

        // 远端已有数据：以远端为准。先把附件拉齐、比较数据库，全部成功后再切换。
        let new_remote_id = remote_id(&config);
        let previous = {
            let inner = self.guard();
            if inner.state.remote_id == new_remote_id {
                inner.state.attachments.clone()
            } else {
                // 换了远端（地址 / 桶 / 前缀不同）：旧同步记录不能拿来判断删除。
                HashMap::new()
            }
        };
        let (attachments, uploaded, downloaded) =
            self.reconcile_attachments(&client, &dirs, &previous, false)?;
        report.uploaded += uploaded;
        report.downloaded += downloaded;

        // 数据库正在使用，不能当场替换；若远端版本与本地不同，提示重启。
        let mut db_state = HashMap::new();
        for (key, path) in self.db_entries(&dirs) {
            if let Some(remote) = client.head_object(key)? {
                let local_sig = db_sig(&path);
                if path.is_file() {
                    let snapshot = snapshot_database_bytes(&path)
                        .map_err(|error| S3Error::Config(format!("无法生成数据库快照：{error}")))?;
                    let remote_bytes = client.get_object(key)?;
                    if remote_bytes.as_deref() != Some(snapshot.as_slice()) {
                        report.restart_required = true;
                    } else {
                        db_state.insert(key.to_string(), SyncedEntry::new(local_sig, remote.etag));
                    }
                } else {
                    report.restart_required = true;
                }
            }
        }

        self.save_config(&config)?;
        {
            let mut inner = self.guard();
            if let Some(mut server) = inner.embedded.take() {
                server.shutdown();
            }
            inner.config = config.clone();
            inner.client = Some(client);
            inner.state.attachments = attachments;
            inner.state.db = db_state;
            inner.state.remote_id = new_remote_id;
            inner.dirs = dirs.clone();
            inner.last_dirs = Some(dirs);
            inner.status = SyncStatus {
                mode: Mode::Remote,
                embedded_endpoint: None,
                remote_endpoint: config.remote.as_ref().map(|remote| remote.endpoint.clone()),
                bucket: config.bucket.clone(),
                prefix: config.prefix.clone(),
                last_sync: Some(now_text()),
                last_error: None,
                pending_restart: report.restart_required,
                syncing: false,
                last_summary: Some(if report.restart_required {
                    "已切换为远程 S3；远端数据库与本地不同，重启应用后生效".to_string()
                } else {
                    format!(
                        "已切换到远程 S3（上传 {}，下载 {}）",
                        report.uploaded, report.downloaded
                    )
                }),
            };
        }
        self.persist_state();
        self.request_sync();
        Ok(report)
    }

    /// 切回内嵌 S3。切换前尽量把远端数据拉回本地缓存，失败也允许切换
    /// （远端数据不会丢，重新启用远程即可再次拉取）。
    ///
    /// 拉取前先按远端对象清单估算还需要写入本地的数据量，并校验对应数据目录
    /// 所在卷的可用空间；空间不足时直接返回错误，不切换模式。
    ///
    /// # Errors
    ///
    /// 本地磁盘空间不足、保存配置或启动内嵌服务失败时返回 [`S3Error`]。
    pub fn disable_remote(&self) -> Result<(), S3Error> {
        {
            let inner = self.guard();
            if inner.config.remote.is_none() {
                return Ok(());
            }
        }
        let result = self.disable_remote_inner();
        if let Err(error) = &result {
            let mut inner = self.guard();
            inner.status.syncing = false;
            inner.status.last_error = Some(error.to_string());
        }
        result
    }

    fn disable_remote_inner(&self) -> Result<(), S3Error> {
        let (config, dirs, state) = {
            let inner = self.guard();
            (
                inner.config.clone(),
                self.current_dirs(&inner),
                inner.state.clone(),
            )
        };

        // 先校验磁盘空间，再拉取远端数据。远端暂时连不上时无法拉取新数据，
        // 保持“尽量拉回、失败也允许切换”的既有行为。
        let mut sync_error = None;
        match S3Client::for_remote(&config, SWITCH_TIMEOUT) {
            Ok(client) => match client.list_objects("") {
                Ok(objects) => {
                    let need = estimate_switch_space(&objects, &dirs, &state);
                    self.ensure_switch_space(&dirs, need)?;
                    {
                        let mut inner = self.guard();
                        inner.status.syncing = true;
                        inner.status.last_error = None;
                    }
                    if let Err(error) = self.sync_remote_blocking(&client, &dirs) {
                        sync_error = Some(error.to_string());
                    }
                }
                Err(error) => {
                    sync_error = Some(error.to_string());
                }
            },
            Err(error) => {
                sync_error = Some(error.to_string());
            }
        }

        let mut next = config.clone();
        next.remote = None;
        let server = start_embedded(&next, &dirs, &self.meta_dir)?;
        self.save_config(&next)?;
        let mut inner = self.guard();
        inner.config = next.clone();
        inner.client = None;
        inner.embedded = Some(server);
        inner.dirs = dirs;
        inner.status = SyncStatus {
            mode: Mode::Embedded,
            embedded_endpoint: inner
                .embedded
                .as_ref()
                .map(|server| server.endpoint().to_string()),
            remote_endpoint: None,
            bucket: next.bucket.clone(),
            prefix: next.prefix.clone(),
            last_sync: inner.status.last_sync.clone(),
            last_error: sync_error,
            pending_restart: false,
            syncing: false,
            last_summary: Some("已切回内嵌 S3（本地模式）".to_string()),
        };
        Ok(())
    }

    fn initialize(&self) {
        let inner = self.guard();
        let config = inner.config.clone();
        let dirs = self.current_dirs(&inner);
        drop(inner);
        if config.remote.is_some() {
            match S3Client::for_remote(&config, STARTUP_TIMEOUT) {
                Ok(startup_client) => {
                    {
                        let mut inner = self.guard();
                        inner.client = S3Client::for_remote(&config, SYNC_TIMEOUT).ok();
                        inner.last_dirs = Some(dirs.clone());
                    }
                    self.prepare_remote_startup(&startup_client, &dirs);
                }
                Err(error) => {
                    self.guard().status.last_error = Some(error.to_string());
                }
            }
        } else if let Err(error) = self.start_embedded(&config, &dirs) {
            self.guard().status.last_error = Some(error.to_string());
        }
    }

    fn start_embedded(&self, config: &S3Config, dirs: &DataDirs) -> Result<(), S3Error> {
        let server = start_embedded(config, dirs, &self.meta_dir)?;
        let mut inner = self.guard();
        inner.embedded = Some(server);
        inner.status.mode = Mode::Embedded;
        inner.status.embedded_endpoint = inner
            .embedded
            .as_ref()
            .map(|server| server.endpoint().to_string());
        Ok(())
    }

    fn spawn_background(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        let handle = thread::Builder::new()
            .name("ngy-s3-sync".to_string())
            .spawn(move || {
                let mut last_run = std::time::Instant::now();
                loop {
                    thread::sleep(Duration::from_millis(500));
                    let Some(manager) = weak.upgrade() else {
                        break;
                    };
                    if manager.shutdown.load(Ordering::SeqCst) {
                        break;
                    }
                    manager.refresh_paths();
                    let woken = manager.wake.swap(false, Ordering::SeqCst);
                    if woken || last_run.elapsed() >= SYNC_INTERVAL {
                        last_run = std::time::Instant::now();
                        manager.sync_if_remote();
                    }
                }
            })
            .ok();
        *self.background.lock().unwrap() = handle;
    }

    fn sync_if_remote(&self) {
        let inner = self.guard();
        if inner.config.remote.is_none() {
            return;
        }
        let Some(client) = inner.client.clone() else {
            return;
        };
        let dirs = self.current_dirs(&inner);
        drop(inner);
        if let Err(error) = self.sync_remote(&client, &dirs) {
            let mut inner = self.guard();
            inner.status.last_error = Some(error.to_string());
            inner.status.syncing = false;
        }
    }

    /// 用户迁移数据目录后，内嵌服务需要换成新的目录映射。
    fn refresh_paths(&self) {
        let inner = self.guard();
        let current = self.current_dirs(&inner);
        if current == inner.dirs {
            return;
        }
        let config = inner.config.clone();
        drop(inner);
        if config.remote.is_none() {
            if let Ok(server) = start_embedded(&config, &current, &self.meta_dir) {
                let mut inner = self.guard();
                if let Some(mut old) = inner.embedded.replace(server) {
                    old.shutdown();
                }
                inner.dirs = current;
                inner.status.embedded_endpoint = inner
                    .embedded
                    .as_ref()
                    .map(|server| server.endpoint().to_string());
            }
        } else {
            self.guard().dirs = current;
        }
    }

    fn prepare_remote_startup(&self, client: &S3Client, dirs: &DataDirs) {
        let result = (|| -> Result<(), S3Error> {
            if !client.head_bucket()? {
                client.create_bucket()?;
            }
            let expected_id = {
                let inner = self.guard();
                remote_id(&inner.config)
            };
            let mut state = {
                let inner = self.guard();
                if inner.state.remote_id == expected_id {
                    inner.state.clone()
                } else {
                    PersistedState {
                        remote_id: expected_id,
                        ..PersistedState::default()
                    }
                }
            };
            // 数据库：必须在应用打开 SQLite 之前完成远端拉取。
            for (key, path) in self.db_entries(dirs) {
                self.reconcile_db_startup(client, key, &path, &mut state)?;
            }
            {
                let mut inner = self.guard();
                inner.state = state;
                inner.status.last_sync = Some(now_text());
                inner.status.last_error = None;
            }
            self.persist_state();
            Ok(())
        })();
        if let Err(error) = result {
            self.guard().status.last_error = Some(error.to_string());
        }
    }

    fn reconcile_db_startup(
        &self,
        client: &S3Client,
        key: &str,
        path: &Path,
        state: &mut PersistedState,
    ) -> Result<(), S3Error> {
        let remote = client.head_object(key)?;
        let local_exists = path.is_file();
        let local_sig = db_sig(path);
        let previous = state.db.get(key).cloned();
        match (remote, previous) {
            (Some(remote), Some(previous)) => {
                if remote.etag == previous.etag {
                    if local_exists && local_sig != previous.sig() {
                        // 上次退出前本地有未上传的改动：先上传，避免丢数据。
                        let entry = upload_database(client, key, path)?;
                        state.db.insert(key.to_string(), entry);
                    } else if !local_exists {
                        download_database(client, key, path)?;
                        state.db.insert(
                            key.to_string(),
                            SyncedEntry::new(db_sig(path), remote.etag.clone()),
                        );
                    } else {
                        state
                            .db
                            .insert(key.to_string(), SyncedEntry::new(local_sig, remote.etag));
                    }
                } else {
                    // 远端变了：以远端为准。覆盖前先把本地库另存一份，避免本地
                    // 未同步的改动被直接丢掉。
                    if local_exists && local_sig != previous.sig() {
                        preserve_local_conflict(path);
                    }
                    download_database(client, key, path)?;
                    state
                        .db
                        .insert(key.to_string(), SyncedEntry::new(db_sig(path), remote.etag));
                }
            }
            (Some(remote), None) => {
                // 没有上次同步记录：远端已有数据，以远端为准。
                preserve_local_conflict(path);
                download_database(client, key, path)?;
                state
                    .db
                    .insert(key.to_string(), SyncedEntry::new(db_sig(path), remote.etag));
            }
            (None, _) => {
                if local_exists {
                    let entry = upload_database(client, key, path)?;
                    state.db.insert(key.to_string(), entry);
                } else {
                    state.db.remove(key);
                }
            }
        }
        Ok(())
    }

    fn seed_remote(
        &self,
        client: &S3Client,
        dirs: &DataDirs,
        remote_id: Option<String>,
    ) -> Result<usize, S3Error> {
        let mut uploaded = 0;
        let mut state = PersistedState {
            remote_id,
            ..PersistedState::default()
        };
        for (key, path) in self.db_entries(dirs) {
            if path.is_file() {
                let entry = upload_database(client, key, &path)?;
                state.db.insert(key.to_string(), entry);
                uploaded += 1;
            }
        }
        let local_files = local_attachment_files(dirs);
        for (key, (path, sig)) in &local_files {
            let bytes = fs::read(path).map_err(|error| S3Error::Config(error.to_string()))?;
            let info = client.put_object(key, &bytes, None)?;
            state
                .attachments
                .insert(key.clone(), SyncedEntry::new(*sig, info.etag));
            uploaded += 1;
        }
        client.put_object(KEY_MARKER, b"1", Some("text/plain"))?;
        {
            let mut inner = self.guard();
            inner.state = state;
        }
        self.persist_state();
        Ok(uploaded)
    }

    fn sync_remote(&self, client: &S3Client, dirs: &DataDirs) -> Result<(), S3Error> {
        let Ok(_guard) = self.sync_lock.try_lock() else {
            return Ok(());
        };
        self.sync_remote_locked(client, dirs)
    }

    /// 等待正在进行的后台同步结束后再完整同步一次，供切回内嵌 S3 使用。
    fn sync_remote_blocking(&self, client: &S3Client, dirs: &DataDirs) -> Result<(), S3Error> {
        let _guard = self
            .sync_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.sync_remote_locked(client, dirs)
    }

    fn sync_remote_locked(&self, client: &S3Client, dirs: &DataDirs) -> Result<(), S3Error> {
        {
            let mut inner = self.guard();
            if inner.config.remote.is_none() {
                return Ok(());
            }
            inner.status.syncing = true;
        }
        let mut state = {
            let inner = self.guard();
            let expected_id = remote_id(&inner.config);
            if inner.state.remote_id == expected_id {
                inner.state.clone()
            } else {
                PersistedState {
                    remote_id: expected_id,
                    ..PersistedState::default()
                }
            }
        };
        let dirs_changed = self
            .guard()
            .last_dirs
            .as_ref()
            .is_some_and(|last| last != dirs);

        let result = (|| -> Result<(usize, usize), S3Error> {
            // 0. 先执行附件删除队列：本地删掉的对象直接从远端移除，避免对账时又拉回来。
            self.process_pending_deletes(client, &mut state)?;
            // 1. 数据库：本地改动生成快照上传；远端改动提示重启（远程为准）。
            for (key, path) in self.db_entries(dirs) {
                self.sync_database(client, key, &path, &mut state)?;
            }
            // 2. 附件与媒体文件：三方合并，冲突以远端为准。
            let previous = state.attachments.clone();
            let (attachments, uploaded, downloaded) =
                self.reconcile_attachments(client, dirs, &previous, dirs_changed)?;
            state.attachments = attachments;
            Ok((uploaded, downloaded))
        })();

        match result {
            Ok((uploaded, downloaded)) => {
                let mut inner = self.guard();
                inner.state = state;
                inner.last_dirs = Some(dirs.clone());
                inner.dirs = dirs.clone();
                inner.status.last_sync = Some(now_text());
                inner.status.last_error = None;
                inner.status.syncing = false;
                inner.status.last_summary = Some(if uploaded == 0 && downloaded == 0 {
                    "已完成一次同步（无附件/媒体变更）".to_string()
                } else {
                    format!("附件/媒体：上传 {uploaded} 个，下载 {downloaded} 个对象")
                });
                drop(inner);
                self.persist_state();
                Ok(())
            }
            Err(error) => {
                let mut inner = self.guard();
                inner.state = state;
                inner.status.last_error = Some(error.to_string());
                inner.status.syncing = false;
                Err(error)
            }
        }
    }

    fn process_pending_deletes(
        &self,
        client: &S3Client,
        state: &mut PersistedState,
    ) -> Result<(), S3Error> {
        let pending: Vec<String> = {
            let inner = self.guard();
            inner.pending_deletes.iter().cloned().collect()
        };
        for key in pending {
            // 删除失败时保留队列并终止本轮同步：不能在远端对象还在时进入对账，
            // 否则本地缺失会被当成缓存缺失重新拉回。
            client.delete_object(&key)?;
            self.guard().pending_deletes.remove(&key);
            state.attachments.remove(&key);
        }
        Ok(())
    }

    fn sync_database(
        &self,
        client: &S3Client,
        key: &str,
        path: &Path,
        state: &mut PersistedState,
    ) -> Result<(), S3Error> {
        let local_exists = path.is_file();
        let local_sig = db_sig(path);
        let previous = state.db.get(key).cloned();
        let remote = client.head_object(key)?;

        if !local_exists {
            if remote.is_some() {
                self.guard().status.pending_restart = true;
            } else {
                state.db.remove(key);
            }
            return Ok(());
        }

        match (remote, previous) {
            (Some(remote), Some(previous)) => {
                if remote.etag != previous.etag {
                    // 远端被其他设备更新：以远端为准，不覆盖远端。
                    self.guard().status.pending_restart = true;
                } else if local_sig != previous.sig() {
                    let entry = upload_database(client, key, path)?;
                    state.db.insert(key.to_string(), entry);
                }
            }
            (Some(remote), None) => {
                // 首次同步且远端已有数据库：比较内容，不同则等重启后拉取。
                let local_bytes = snapshot_database_bytes(path)
                    .map_err(|error| S3Error::Config(format!("无法生成数据库快照：{error}")))?;
                let remote_bytes = client.get_object(key)?;
                if remote_bytes.as_deref() == Some(local_bytes.as_slice()) {
                    state
                        .db
                        .insert(key.to_string(), SyncedEntry::new(local_sig, remote.etag));
                } else {
                    self.guard().status.pending_restart = true;
                }
            }
            (None, _) => {
                let entry = upload_database(client, key, path)?;
                state.db.insert(key.to_string(), entry);
            }
        }
        Ok(())
    }

    fn reconcile_attachments(
        &self,
        client: &S3Client,
        dirs: &DataDirs,
        previous: &HashMap<String, SyncedEntry>,
        _dirs_changed: bool,
    ) -> Result<(HashMap<String, SyncedEntry>, usize, usize), S3Error> {
        let local = local_attachment_files(dirs);
        let mut remote = HashMap::new();
        for object in client.list_objects(ATTACHMENTS_PREFIX)? {
            remote.insert(object.key.clone(), object);
        }
        for object in client.list_objects(TASK_CONTENT_PREFIX)? {
            remote.insert(object.key.clone(), object);
        }
        let mut keys = BTreeSet::new();
        keys.extend(local.keys().cloned());
        keys.extend(remote.keys().cloned());
        keys.extend(previous.keys().cloned());

        let mut next = HashMap::new();
        let mut uploaded = 0;
        let mut downloaded = 0;
        for key in keys {
            let local_entry = local.get(&key);
            let remote_entry = remote.get(&key);
            let prev = previous.get(&key);
            match (local_entry, remote_entry, prev) {
                (Some((path, sig)), Some(info), Some(prev)) => {
                    let local_changed = *sig != prev.sig();
                    let remote_changed = info.etag != prev.etag;
                    if !local_changed && !remote_changed {
                        next.insert(key, prev.clone());
                    } else if local_changed && !remote_changed {
                        if let Some(entry) = upload_file(client, &key, path, *sig)? {
                            next.insert(key, entry);
                            uploaded += 1;
                        }
                    } else {
                        // 只有远端变了，或两边都变了：以远端为准。
                        if file_matches_etag(path, &info.etag) {
                            next.insert(key, SyncedEntry::new(*sig, info.etag.clone()));
                        } else if let Some(entry) = download_file(client, &key, path, info)? {
                            next.insert(key, entry);
                            downloaded += 1;
                        }
                    }
                }
                (Some((path, _sig)), Some(info), None) => {
                    // 首次同时见到两边：远端为准。
                    if file_matches_etag(path, &info.etag) {
                        next.insert(key, SyncedEntry::new(file_sig(path), info.etag.clone()));
                    } else if let Some(entry) = download_file(client, &key, path, info)? {
                        next.insert(key, entry);
                        downloaded += 1;
                    }
                }
                (Some((path, _sig)), None, Some(_)) => {
                    // 远端已删除：本地缓存跟着删。
                    let _ = fs::remove_file(path);
                }
                (Some((path, sig)), None, None) => {
                    if let Some(entry) = upload_file(client, &key, path, *sig)? {
                        next.insert(key, entry);
                        uploaded += 1;
                    }
                }
                (None, Some(info), _) => {
                    // 远端存在、本地缓存缺失：拉回本地。
                    let target = local_attachment_path(dirs, &key);
                    if let Some(target) = target {
                        if let Some(entry) = download_file(client, &key, &target, info)? {
                            next.insert(key, entry);
                            downloaded += 1;
                        }
                    }
                }
                (None, None, Some(_)) => {}
                (None, None, None) => {}
            }
        }
        Ok((next, uploaded, downloaded))
    }

    fn db_entries(&self, dirs: &DataDirs) -> Vec<(&'static str, PathBuf)> {
        vec![
            (KEY_GITHUB_DB, dirs.github.join("library.db")),
            (KEY_MIN_ACTION_DB, dirs.min_action.join("data.db")),
        ]
    }

    fn current_dirs(&self, inner: &Inner) -> DataDirs {
        // 正式运行时跟随用户设置的位置迁移；测试注入的目录保持固定。
        if self.follow_current {
            DataDirs::current()
        } else {
            inner.dirs.clone()
        }
    }

    /// 校验切回内嵌 S3 所需的本地磁盘空间。
    ///
    /// 同一卷上的多个数据目录先合并需求再校验，避免分别比较时漏掉合计超限。
    fn ensure_switch_space(&self, dirs: &DataDirs, need: SwitchSpace) -> Result<(), S3Error> {
        let mut checks: Vec<(String, PathBuf, u64)> = Vec::new();
        let mut by_volume: HashMap<String, (u64, PathBuf, String)> = HashMap::new();
        for (label, dir, bytes) in [
            ("GitHub 数据目录", &dirs.github, need.github),
            ("最小行动数据目录", &dirs.min_action, need.min_action),
        ] {
            if bytes == 0 {
                continue;
            }
            if let Some(volume) = crate::s3::disk::volume_id(dir) {
                let entry = by_volume
                    .entry(volume)
                    .or_insert_with(|| (0, dir.clone(), label.to_string()));
                entry.0 = entry.0.saturating_add(bytes);
                entry.2 = "本地数据目录".to_string();
            } else {
                checks.push((label.to_string(), dir.clone(), bytes));
            }
        }
        for (bytes, dir, label) in by_volume.into_values() {
            checks.push((label, dir, bytes));
        }

        for (label, dir, bytes) in checks {
            let required = bytes.saturating_add(SWITCH_SPACE_MARGIN);
            let available = self.available_space(&dir)?;
            if available < required {
                return Err(S3Error::DiskSpace(format!(
                    "本地磁盘空间不足：切回内嵌 S3 需要约 {}（{label}），当前可用 {}（{}）",
                    crate::s3::format_bytes(required),
                    crate::s3::format_bytes(available),
                    dir.display()
                )));
            }
        }
        Ok(())
    }

    fn available_space(&self, path: &Path) -> Result<u64, S3Error> {
        #[cfg(test)]
        if let Some(bytes) = *self
            .space_override
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            return Ok(bytes);
        }
        crate::s3::disk::available_space(path).map_err(|error| {
            S3Error::DiskSpace(format!(
                "无法检查本地磁盘空间（{}）：{error}",
                path.display()
            ))
        })
    }

    #[cfg(test)]
    fn set_available_space_override(&self, bytes: Option<u64>) {
        *self
            .space_override
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = bytes;
    }

    fn save_config(&self, config: &S3Config) -> Result<(), S3Error> {
        save_config_to(&self.config_path, config)
            .map_err(|error: ConfigError| S3Error::Config(error.to_string()))
    }

    fn persist_state(&self) {
        let state = self.guard().state.clone();
        if let Ok(text) = serde_json::to_string_pretty(&state) {
            let _ = fs::write(&self.state_path, text);
        }
    }

    fn guard(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// 切回内嵌 S3 时按数据目录估算还需要写入本地的字节数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SwitchSpace {
    github: u64,
    min_action: u64,
}

fn estimate_switch_space(
    objects: &[ObjectInfo],
    dirs: &DataDirs,
    state: &PersistedState,
) -> SwitchSpace {
    let mut need = SwitchSpace::default();
    for object in objects {
        let key = object.key.as_str();
        if key.starts_with("_sync/") {
            continue;
        }
        if key == KEY_GITHUB_DB {
            let path = dirs.github.join("library.db");
            if needs_download(&path, object, state.db.get(key)) {
                need.github = need.github.saturating_add(object.size);
            }
        } else if key == KEY_MIN_ACTION_DB {
            let path = dirs.min_action.join("data.db");
            if needs_download(&path, object, state.db.get(key)) {
                need.min_action = need.min_action.saturating_add(object.size);
            }
        } else if key.starts_with(ATTACHMENTS_PREFIX) || key.starts_with(TASK_CONTENT_PREFIX) {
            let Some(path) = local_attachment_path(dirs, key) else {
                continue;
            };
            if needs_download(&path, object, state.attachments.get(key)) {
                need.min_action = need.min_action.saturating_add(object.size);
            }
        }
    }
    need
}

fn needs_download(path: &Path, object: &ObjectInfo, previous: Option<&SyncedEntry>) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return true;
    };
    if metadata.len() != object.size {
        return true;
    }
    previous.map_or(true, |entry| entry.etag != object.etag)
}

fn start_embedded(
    config: &S3Config,
    dirs: &DataDirs,
    meta_dir: &Path,
) -> Result<EmbeddedServer, S3Error> {
    EmbeddedServer::start(
        &config.bucket,
        EmbeddedRoots {
            github_dir: dirs.github.clone(),
            min_action_dir: dirs.min_action.clone(),
            meta_dir: meta_dir.to_path_buf(),
        },
    )
    .map_err(|error| S3Error::Config(error.to_string()))
}

fn load_state(path: &Path) -> PersistedState {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn now_text() -> String {
    Local::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}

fn file_sig(path: &Path) -> FileSig {
    let Ok(metadata) = fs::metadata(path) else {
        return FileSig::default();
    };
    let mtime_ns = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos() as u64);
    FileSig {
        size: metadata.len(),
        mtime_ns,
    }
}

/// 数据库签名覆盖主库与 WAL，任一变化都触发重新快照。
///
/// 不包含 `-shm`：共享内存文件在只读访问时也会变动，纳入签名会导致无意义的
/// 周期性上传。
fn db_sig(path: &Path) -> FileSig {
    let mut size = 0u64;
    let mut mtime_ns = 0u64;
    for suffix in ["", "-wal"] {
        let candidate = PathBuf::from(format!("{}{}", path.display(), suffix));
        let Ok(metadata) = fs::metadata(&candidate) else {
            continue;
        };
        size = size.wrapping_add(metadata.len());
        if let Ok(modified) = metadata.modified() {
            if let Ok(duration) = modified.duration_since(UNIX_EPOCH) {
                mtime_ns = mtime_ns.max(duration.as_nanos() as u64);
            }
        }
    }
    FileSig { size, mtime_ns }
}

fn snapshot_database_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let temporary = temp_path("db-snapshot");
    let result = (|| -> Result<Vec<u8>, String> {
        snapshot_database(path, &temporary)?;
        fs::read(&temporary).map_err(|error| format!("读取临时快照失败：{error}"))
    })();
    let _ = fs::remove_file(&temporary);
    result
}

fn snapshot_database(source: &Path, destination: &Path) -> Result<(), String> {
    let source_conn = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|error| format!("打开数据库 {} 失败：{error}", source.display()))?;
    let _ = source_conn.busy_timeout(Duration::from_secs(2));
    let mut destination_conn = Connection::open(destination)
        .map_err(|error| format!("创建临时快照 {} 失败：{error}", destination.display()))?;
    {
        let backup = rusqlite::backup::Backup::new(&source_conn, &mut destination_conn)
            .map_err(|error| format!("初始化在线备份失败：{error}"))?;
        backup
            .run_to_completion(64, Duration::from_millis(2), None)
            .map_err(|error| format!("在线备份失败：{error}"))?;
    }
    Ok(())
}

fn upload_database(client: &S3Client, key: &str, path: &Path) -> Result<SyncedEntry, S3Error> {
    let sig = db_sig(path);
    let bytes = snapshot_database_bytes(path)
        .map_err(|error| S3Error::Config(format!("无法生成数据库快照：{error}")))?;
    let info = client.put_object(key, &bytes, Some("application/octet-stream"))?;
    Ok(SyncedEntry::new(sig, info.etag))
}

fn download_database(client: &S3Client, key: &str, target: &Path) -> Result<(), S3Error> {
    let bytes = client
        .get_object(key)?
        .ok_or_else(|| S3Error::Config(format!("远端数据库 {key} 不存在")))?;
    restore_database(&bytes, target)
        .map_err(|error| S3Error::Config(format!("恢复数据库失败：{error}")))?;
    Ok(())
}

/// 远端即将覆盖本地数据库时，把本地库另存为冲突副本，供用户手动恢复。
fn preserve_local_conflict(path: &Path) {
    if !path.is_file() {
        return;
    }
    let file_name = path.file_name().map_or_else(
        || "data.db".to_string(),
        |name| name.to_string_lossy().to_string(),
    );
    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let backup = path.with_file_name(format!("{file_name}.local-conflict-{stamp}.db"));
    let _ = snapshot_database(path, &backup);
}

fn restore_database(bytes: &[u8], target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建数据目录失败：{error}"))?;
    }
    let temporary = target.with_file_name(format!(
        "{}.s3-restore-{}",
        target.file_name().map_or_else(
            || "db".to_string(),
            |name| name.to_string_lossy().to_string()
        ),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&temporary, bytes).map_err(|error| format!("写入临时数据库失败：{error}"))?;
    let verified = (|| -> Result<(), String> {
        let connection =
            Connection::open(&temporary).map_err(|error| format!("打开临时数据库失败：{error}"))?;
        let result: String = connection
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .map_err(|error| format!("完整性检查失败：{error}"))?;
        if !result.eq_ignore_ascii_case("ok") {
            return Err("SQLite 完整性检查未通过".to_string());
        }
        Ok(())
    })();
    if let Err(error) = verified {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    for suffix in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{}", target.display(), suffix));
        let _ = fs::remove_file(sidecar);
    }
    let replaced = (|| -> Result<(), String> {
        if target.exists() {
            fs::remove_file(target).map_err(|error| format!("替换本地数据库失败：{error}"))?;
        }
        fs::rename(&temporary, target).map_err(|error| format!("替换本地数据库失败：{error}"))
    })();
    if replaced.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    replaced
}

fn upload_file(
    client: &S3Client,
    key: &str,
    path: &Path,
    sig: FileSig,
) -> Result<Option<SyncedEntry>, S3Error> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(S3Error::Config(format!("读取 {path:?} 失败：{error}"))),
    };
    let info = client.put_object(key, &bytes, None)?;
    Ok(Some(SyncedEntry::new(sig, info.etag)))
}

fn download_file(
    client: &S3Client,
    key: &str,
    target: &Path,
    info: &ObjectInfo,
) -> Result<Option<SyncedEntry>, S3Error> {
    let Some(bytes) = client.get_object(key)? else {
        return Ok(None);
    };
    write_atomic(target, &bytes)
        .map_err(|error| S3Error::Config(format!("写入缓存文件失败：{error}")))?;
    Ok(Some(SyncedEntry::new(file_sig(target), info.etag.clone())))
}

fn write_atomic(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = target.with_file_name(format!(
        "{}.tmp-{}",
        target.file_name().map_or_else(
            || "object".to_string(),
            |name| name.to_string_lossy().to_string()
        ),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&temporary, bytes)?;
    if target.exists() {
        let _ = fs::remove_file(target);
    }
    match fs::rename(&temporary, target) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(&temporary);
            Err(error)
        }
    }
}

/// 本地文件内容是否与远端 ETag 相同。
///
/// 远端 ETag 为 32 位十六进制时按单段上传的 MD5 处理（AWS S3、MinIO 等常见）；
/// 分片上传或非 MD5 的 ETag 直接返回 `false`，交给下载流程以远端为准。
fn file_matches_etag(path: &Path, etag: &str) -> bool {
    let etag = etag.trim_matches('"');
    if etag.len() != 32 || !etag.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return false;
    }
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut hasher = Md5::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        match std::io::Read::read(&mut file, &mut buffer) {
            Ok(0) => break,
            Ok(read) => hasher.update(&buffer[..read]),
            Err(_) => return false,
        }
    }
    let digest = hex::encode(hasher.finalize());
    digest.eq_ignore_ascii_case(etag)
}

fn local_attachment_files(dirs: &DataDirs) -> HashMap<String, (PathBuf, FileSig)> {
    let mut files = HashMap::new();
    collect_local_files(
        &dirs.min_action.join("attachments"),
        ATTACHMENTS_PREFIX,
        &mut files,
    );
    collect_local_files(
        &dirs.min_action.join("task_content"),
        TASK_CONTENT_PREFIX,
        &mut files,
    );
    files
}

fn collect_local_files(
    root: &Path,
    key_prefix: &str,
    files: &mut HashMap<String, (PathBuf, FileSig)>,
) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.contains(".tmp-") {
            continue;
        }
        if file_type.is_dir() {
            collect_local_files(&path, &format!("{key_prefix}{name}/"), files);
        } else if file_type.is_file() {
            let key = format!("{key_prefix}{name}");
            files.insert(key, (path.clone(), file_sig(&path)));
        }
    }
}

fn local_attachment_path(dirs: &DataDirs, key: &str) -> Option<PathBuf> {
    if let Some(rest) = key.strip_prefix(ATTACHMENTS_PREFIX) {
        Some(dirs.min_action.join("attachments").join(rest))
    } else if let Some(rest) = key.strip_prefix(TASK_CONTENT_PREFIX) {
        Some(dirs.min_action.join("task_content").join(rest))
    } else {
        None
    }
}

fn temp_path(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "ngy-s3-{tag}-{}-{}.tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::s3::embedded::EmbeddedServer;
    use std::time::SystemTime;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ngy-s3-sync-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |value| value.as_nanos())
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_database(path: &Path, value: &str) {
        let connection = Connection::open(path).unwrap();
        connection
            .execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE t (v TEXT);")
            .unwrap();
        connection
            .execute("INSERT INTO t (v) VALUES (?1)", [value])
            .unwrap();
    }

    fn read_value(path: &Path) -> String {
        let connection = Connection::open(path).unwrap();
        connection
            .query_row("SELECT v FROM t LIMIT 1", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn embedded_mode_serves_local_data_without_copying() {
        let root = temp_dir("embedded");
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(dirs.min_action.join("attachments/7")).unwrap();
        fs::write(dirs.github.join("library.db"), b"db").unwrap();
        fs::write(dirs.min_action.join("attachments/7/a.png"), b"png").unwrap();
        let manager =
            StorageManager::load(root.join("s3.json"), root.join("meta"), dirs.clone(), false);
        let status = manager.status();
        assert_eq!(status.mode, Mode::Embedded);
        let endpoint = status.embedded_endpoint.unwrap();
        let client = S3Client::from_parts(
            &endpoint,
            "us-east-1",
            "ngy-ai-workspace",
            "key",
            "secret",
            true,
            "",
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(
            client.get_object("github/library.db").unwrap().unwrap(),
            b"db"
        );
        assert_eq!(
            client
                .get_object("min-action/attachments/7/a.png")
                .unwrap()
                .unwrap(),
            b"png"
        );
        manager.stop();
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn browse_api_lists_and_reads_prefix_in_embedded_and_remote_modes() {
        let root = temp_dir("browse");
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(dirs.min_action.join("attachments/1")).unwrap();
        fs::write(dirs.github.join("library.db"), b"hello world").unwrap();
        fs::write(dirs.min_action.join("attachments/1/a.bin"), [0, 1, 2, 3, 4]).unwrap();
        let expected_local = dirs.min_action.join("attachments/1/a.bin");

        let manager = StorageManager::load(
            root.join("embedded.json"),
            root.join("embedded-meta"),
            dirs,
            false,
        );
        let objects = manager.list_objects("").unwrap();
        let keys: Vec<&str> = objects.iter().map(|object| object.key.as_str()).collect();
        assert!(keys.contains(&"github/library.db"));
        assert!(keys.contains(&"min-action/attachments/1/a.bin"));
        assert_eq!(
            manager
                .get_object_prefix("github/library.db", 5)
                .unwrap()
                .unwrap(),
            b"hello"
        );
        assert_eq!(
            manager
                .get_object("min-action/attachments/1/a.bin")
                .unwrap()
                .unwrap(),
            vec![0, 1, 2, 3, 4]
        );
        assert!(manager.get_object("missing").unwrap().is_none());
        assert_eq!(
            manager.embedded_object_path("min-action/attachments/1/a.bin"),
            Some(expected_local),
            "内嵌模式下应直接映射到本机文件"
        );
        assert!(manager.embedded_object_path("missing").is_none());
        manager.stop();

        // 远程 + 前缀：内嵌服务里放在 meta 目录模拟带前缀的远端对象。
        let remote_root = root.join("remote");
        let remote = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: remote_root.join("github"),
                min_action_dir: remote_root.join("min-action"),
                meta_dir: remote_root.join("meta"),
            },
        )
        .unwrap();
        fs::create_dir_all(remote_root.join("meta/workspace/github")).unwrap();
        fs::write(
            remote_root.join("meta/workspace/github/note.txt"),
            b"hello remote",
        )
        .unwrap();

        let config_path = root.join("remote.json");
        save_config_to(
            &config_path,
            &S3Config {
                remote: Some(RemoteS3 {
                    endpoint: remote.endpoint().to_string(),
                    region: "us-east-1".to_string(),
                    access_key: "key".to_string(),
                    secret_key: "secret".to_string(),
                    path_style: true,
                }),
                bucket: "bucket".to_string(),
                prefix: "workspace".to_string(),
            },
        )
        .unwrap();
        let remote_dirs = DataDirs {
            github: root.join("remote-local/github"),
            min_action: root.join("remote-local/min-action"),
        };
        let manager =
            StorageManager::load(config_path, root.join("remote-meta"), remote_dirs, false);
        assert_eq!(manager.status().mode, Mode::Remote);
        let objects = manager.list_objects("").unwrap();
        assert_eq!(objects.len(), 1);
        assert_eq!(objects[0].key, "github/note.txt");
        assert_eq!(
            manager
                .get_object_prefix("github/note.txt", 5)
                .unwrap()
                .unwrap(),
            b"hello"
        );
        let streamed = root.join("streamed-note.txt");
        assert!(
            manager
                .download_object_to_file("github/note.txt", &streamed)
                .unwrap(),
            "流式下载应成功写入本地文件"
        );
        assert_eq!(fs::read(&streamed).unwrap(), b"hello remote");
        // 缓存文件已存在时直接复用，不重复下载或覆盖。
        fs::write(&streamed, b"cached").unwrap();
        assert!(
            manager
                .download_object_to_file("github/note.txt", &streamed)
                .unwrap()
        );
        assert_eq!(fs::read(&streamed).unwrap(), b"cached");
        manager.stop();
        drop(remote);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn enabling_remote_seeds_empty_remote_and_switches_to_remote_mode() {
        let root = temp_dir("seed");
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(dirs.min_action.join("attachments/1")).unwrap();
        make_database(&dirs.github.join("library.db"), "github");
        make_database(&dirs.min_action.join("data.db"), "action");
        fs::write(dirs.min_action.join("attachments/1/a.png"), b"image").unwrap();

        // 用另一个内嵌服务模拟远程 S3。
        let remote_root = root.join("remote");
        fs::create_dir_all(remote_root.join("github")).unwrap();
        fs::create_dir_all(remote_root.join("min-action")).unwrap();
        let remote = EmbeddedServer::start(
            "remote-bucket",
            EmbeddedRoots {
                github_dir: remote_root.join("github"),
                min_action_dir: remote_root.join("min-action"),
                meta_dir: remote_root.join("meta"),
            },
        )
        .unwrap();

        let manager =
            StorageManager::load(root.join("s3.json"), root.join("meta"), dirs.clone(), false);
        assert_eq!(manager.status().mode, Mode::Embedded);
        let report = manager
            .enable_remote(
                RemoteS3 {
                    endpoint: remote.endpoint().to_string(),
                    region: "us-east-1".to_string(),
                    access_key: "key".to_string(),
                    secret_key: "secret".to_string(),
                    path_style: true,
                },
                "remote-bucket".to_string(),
                String::new(),
            )
            .unwrap();
        assert!(!report.restart_required);
        assert!(report.uploaded >= 3, "应上传两个数据库和附件：{report:?}");
        assert_eq!(manager.status().mode, Mode::Remote);
        assert_eq!(read_value(&remote_root.join("github/library.db")), "github");
        assert_eq!(
            read_value(&remote_root.join("min-action/data.db")),
            "action"
        );
        assert_eq!(
            fs::read(remote_root.join("min-action/attachments/1/a.png")).unwrap(),
            b"image"
        );
        manager.stop();
        drop(remote);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn remote_mode_pulls_newer_database_and_attachments_on_startup() {
        let root = temp_dir("pull");
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(&dirs.min_action).unwrap();
        make_database(&dirs.github.join("library.db"), "old");
        make_database(&dirs.min_action.join("data.db"), "old-action");

        let remote_root = root.join("remote");
        fs::create_dir_all(remote_root.join("github")).unwrap();
        fs::create_dir_all(remote_root.join("min-action/attachments/9")).unwrap();
        make_database(&remote_root.join("github/library.db"), "remote-new");
        make_database(&remote_root.join("min-action/data.db"), "remote-action");
        fs::write(
            remote_root.join("min-action/attachments/9/b.png"),
            b"remote-img",
        )
        .unwrap();
        let remote = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: remote_root.join("github"),
                min_action_dir: remote_root.join("min-action"),
                meta_dir: remote_root.join("meta"),
            },
        )
        .unwrap();

        let config_path = root.join("s3.json");
        save_config_to(
            &config_path,
            &S3Config {
                remote: Some(RemoteS3 {
                    endpoint: remote.endpoint().to_string(),
                    region: "us-east-1".to_string(),
                    access_key: "key".to_string(),
                    secret_key: "secret".to_string(),
                    path_style: true,
                }),
                bucket: "bucket".to_string(),
                prefix: String::new(),
            },
        )
        .unwrap();

        let manager = StorageManager::load(config_path, root.join("meta"), dirs.clone(), false);
        assert_eq!(manager.status().mode, Mode::Remote);
        assert_eq!(read_value(&dirs.github.join("library.db")), "remote-new");
        assert_eq!(
            read_value(&dirs.min_action.join("data.db")),
            "remote-action"
        );

        // 附件在后台同步里拉取。
        manager.sync_if_remote();
        assert_eq!(
            fs::read(dirs.min_action.join("attachments/9/b.png")).unwrap(),
            b"remote-img"
        );
        manager.stop();
        drop(remote);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn sync_uploads_local_database_and_attachment_changes() {
        let root = temp_dir("push");
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(&dirs.min_action).unwrap();
        make_database(&dirs.github.join("library.db"), "v1");
        make_database(&dirs.min_action.join("data.db"), "a1");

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
        let config_path = root.join("s3.json");
        let manager = StorageManager::load(config_path, root.join("meta"), dirs.clone(), false);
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

        // 本地新增附件并修改数据库，同步后应出现在远端。
        fs::create_dir_all(dirs.min_action.join("task_content/3")).unwrap();
        fs::write(dirs.min_action.join("task_content/3/c.mp4"), b"video").unwrap();
        {
            let connection = Connection::open(dirs.github.join("library.db")).unwrap();
            connection.execute("UPDATE t SET v = 'v2'", []).unwrap();
        }
        manager.sync_if_remote();
        assert_eq!(
            fs::read(remote_root.join("min-action/task_content/3/c.mp4")).unwrap(),
            b"video"
        );
        assert_eq!(read_value(&remote_root.join("github/library.db")), "v2");
        manager.stop();
        drop(remote);
        fs::remove_dir_all(&root).ok();
    }

    fn remote_config(endpoint: &str, bucket: &str) -> S3Config {
        S3Config {
            remote: Some(RemoteS3 {
                endpoint: endpoint.to_string(),
                region: "us-east-1".to_string(),
                access_key: "key".to_string(),
                secret_key: "secret".to_string(),
                path_style: true,
            }),
            bucket: bucket.to_string(),
            prefix: String::new(),
        }
    }

    #[test]
    fn disabling_remote_switches_back_to_embedded_with_cached_data() {
        let root = temp_dir("disable");
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(&dirs.min_action).unwrap();
        let remote_root = root.join("remote");
        fs::create_dir_all(remote_root.join("github")).unwrap();
        fs::create_dir_all(remote_root.join("min-action")).unwrap();
        make_database(&remote_root.join("github/library.db"), "from-remote");
        make_database(&remote_root.join("min-action/data.db"), "from-remote");
        let remote = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: remote_root.join("github"),
                min_action_dir: remote_root.join("min-action"),
                meta_dir: remote_root.join("meta"),
            },
        )
        .unwrap();
        let config_path = root.join("s3.json");
        save_config_to(&config_path, &remote_config(remote.endpoint(), "bucket")).unwrap();
        let manager =
            StorageManager::load(config_path.clone(), root.join("meta"), dirs.clone(), false);
        assert_eq!(manager.status().mode, Mode::Remote);
        manager.disable_remote().unwrap();
        assert_eq!(manager.status().mode, Mode::Embedded);
        assert!(load_config_from(&config_path).remote.is_none());
        let endpoint = manager.status().embedded_endpoint.unwrap();
        let client = S3Client::from_parts(
            &endpoint,
            "us-east-1",
            "bucket",
            "key",
            "secret",
            true,
            "",
            Duration::from_secs(5),
        )
        .unwrap();
        let bytes = client.get_object("github/library.db").unwrap().unwrap();
        let temp = root.join("check.db");
        fs::write(&temp, bytes).unwrap();
        assert_eq!(read_value(&temp), "from-remote");
        manager.stop();
        drop(remote);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn disabling_remote_checks_local_disk_space_before_switching() {
        let root = temp_dir("disable-space");
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(&dirs.min_action).unwrap();
        let remote_root = root.join("remote");
        fs::create_dir_all(remote_root.join("github")).unwrap();
        fs::create_dir_all(remote_root.join("min-action/attachments/1")).unwrap();
        make_database(&remote_root.join("github/library.db"), "from-remote");
        make_database(&remote_root.join("min-action/data.db"), "from-remote");
        fs::write(
            remote_root.join("min-action/attachments/1/big.bin"),
            vec![7u8; 1024 * 1024],
        )
        .unwrap();
        let remote = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: remote_root.join("github"),
                min_action_dir: remote_root.join("min-action"),
                meta_dir: remote_root.join("meta"),
            },
        )
        .unwrap();
        let config_path = root.join("s3.json");
        save_config_to(&config_path, &remote_config(remote.endpoint(), "bucket")).unwrap();
        let manager =
            StorageManager::load(config_path.clone(), root.join("meta"), dirs.clone(), false);
        assert_eq!(manager.status().mode, Mode::Remote);
        assert!(
            !dirs.min_action.join("attachments/1/big.bin").exists(),
            "附件应只在同步时拉回本地"
        );

        // 可用空间小于待拉取附件 + 安全余量：拒绝切换，保持远程模式。
        manager.set_available_space_override(Some(1024 * 1024));
        let error = manager
            .disable_remote()
            .expect_err("本地磁盘空间不足时应拒绝切回内嵌 S3");
        assert!(
            matches!(error, S3Error::DiskSpace(_)),
            "应返回磁盘空间错误：{error}"
        );
        assert!(error.to_string().contains("本地磁盘空间不足"));
        assert_eq!(manager.status().mode, Mode::Remote);
        assert!(load_config_from(&config_path).remote.is_some());
        assert!(manager.status().last_error.is_some());

        // 空间充足后允许切换，并照常拉回远端附件。
        manager.set_available_space_override(Some(64 * 1024 * 1024));
        manager.disable_remote().unwrap();
        assert_eq!(manager.status().mode, Mode::Embedded);
        assert!(dirs.min_action.join("attachments/1/big.bin").is_file());
        manager.stop();
        drop(remote);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn remote_database_change_waits_for_restart_instead_of_being_overwritten() {
        let root = temp_dir("conflict");
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(&dirs.min_action).unwrap();
        let remote_root = root.join("remote");
        fs::create_dir_all(remote_root.join("github")).unwrap();
        fs::create_dir_all(remote_root.join("min-action")).unwrap();
        make_database(&remote_root.join("github/library.db"), "v1");
        make_database(&remote_root.join("min-action/data.db"), "v1");
        let remote = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: remote_root.join("github"),
                min_action_dir: remote_root.join("min-action"),
                meta_dir: remote_root.join("meta"),
            },
        )
        .unwrap();
        let config_path = root.join("s3.json");
        save_config_to(&config_path, &remote_config(remote.endpoint(), "bucket")).unwrap();
        let manager = StorageManager::load(config_path, root.join("meta"), dirs.clone(), false);
        // 模拟另一台设备更新远端数据库。
        {
            let connection = Connection::open(remote_root.join("github/library.db")).unwrap();
            connection
                .execute("UPDATE t SET v = 'remote-v2'", [])
                .unwrap();
        }
        manager.sync_if_remote();
        assert!(manager.status().pending_restart);
        assert_eq!(read_value(&dirs.github.join("library.db")), "v1");
        assert_eq!(
            read_value(&remote_root.join("github/library.db")),
            "remote-v2"
        );
        manager.stop();
        drop(remote);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn remote_deletion_removes_the_local_cache_file() {
        let root = temp_dir("delete-cache");
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(&dirs.min_action).unwrap();
        let remote_root = root.join("remote");
        fs::create_dir_all(remote_root.join("github")).unwrap();
        fs::create_dir_all(remote_root.join("min-action/attachments/5")).unwrap();
        make_database(&remote_root.join("github/library.db"), "db");
        make_database(&remote_root.join("min-action/data.db"), "db");
        fs::write(remote_root.join("min-action/attachments/5/a.png"), b"img").unwrap();
        let remote = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: remote_root.join("github"),
                min_action_dir: remote_root.join("min-action"),
                meta_dir: remote_root.join("meta"),
            },
        )
        .unwrap();
        let config_path = root.join("s3.json");
        save_config_to(&config_path, &remote_config(remote.endpoint(), "bucket")).unwrap();
        let manager = StorageManager::load(config_path, root.join("meta"), dirs.clone(), false);
        manager.sync_if_remote();
        let cached = dirs.min_action.join("attachments/5/a.png");
        assert!(cached.is_file());
        fs::remove_file(remote_root.join("min-action/attachments/5/a.png")).unwrap();
        manager.sync_if_remote();
        assert!(!cached.exists(), "远端删除后本地缓存应随之删除");
        manager.stop();
        drop(remote);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn switching_to_another_remote_does_not_delete_local_cache_files() {
        let root = temp_dir("switch-remote");
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(dirs.min_action.join("attachments/1")).unwrap();
        make_database(&dirs.github.join("library.db"), "local");
        make_database(&dirs.min_action.join("data.db"), "local");
        fs::write(dirs.min_action.join("attachments/1/keep.png"), b"keep").unwrap();

        let remote_a_root = root.join("remote-a");
        fs::create_dir_all(remote_a_root.join("github")).unwrap();
        fs::create_dir_all(remote_a_root.join("min-action")).unwrap();
        let remote_a = EmbeddedServer::start(
            "bucket-a",
            EmbeddedRoots {
                github_dir: remote_a_root.join("github"),
                min_action_dir: remote_a_root.join("min-action"),
                meta_dir: remote_a_root.join("meta"),
            },
        )
        .unwrap();

        // 远端 B 已有一个不同的数据库，但没有附件。
        let remote_b_root = root.join("remote-b");
        fs::create_dir_all(remote_b_root.join("github")).unwrap();
        fs::create_dir_all(remote_b_root.join("min-action")).unwrap();
        make_database(&remote_b_root.join("github/library.db"), "remote-b");
        let remote_b = EmbeddedServer::start(
            "bucket-b",
            EmbeddedRoots {
                github_dir: remote_b_root.join("github"),
                min_action_dir: remote_b_root.join("min-action"),
                meta_dir: remote_b_root.join("meta"),
            },
        )
        .unwrap();

        let manager =
            StorageManager::load(root.join("s3.json"), root.join("meta"), dirs.clone(), false);
        manager
            .enable_remote(
                RemoteS3 {
                    endpoint: remote_a.endpoint().to_string(),
                    region: "us-east-1".to_string(),
                    access_key: "key".to_string(),
                    secret_key: "secret".to_string(),
                    path_style: true,
                },
                "bucket-a".to_string(),
                String::new(),
            )
            .unwrap();
        manager.disable_remote().unwrap();

        let report = manager
            .enable_remote(
                RemoteS3 {
                    endpoint: remote_b.endpoint().to_string(),
                    region: "us-east-1".to_string(),
                    access_key: "key".to_string(),
                    secret_key: "secret".to_string(),
                    path_style: true,
                },
                "bucket-b".to_string(),
                String::new(),
            )
            .unwrap();
        assert!(report.restart_required, "远端 B 的数据库与本地不同");
        assert!(
            dirs.min_action.join("attachments/1/keep.png").is_file(),
            "换远端不能把本地缓存附件删掉"
        );
        assert_eq!(
            fs::read(remote_b_root.join("min-action/attachments/1/keep.png")).unwrap(),
            b"keep",
            "本地独有的附件应上传到新的远端"
        );
        manager.stop();
        drop(remote_a);
        drop(remote_b);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn startup_remote_win_preserves_a_local_conflict_copy() {
        let root = temp_dir("conflict-copy");
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(&dirs.min_action).unwrap();
        make_database(&dirs.github.join("library.db"), "v1");
        make_database(&dirs.min_action.join("data.db"), "v1");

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
        let config_path = root.join("s3.json");
        let manager =
            StorageManager::load(config_path.clone(), root.join("meta"), dirs.clone(), false);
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
        manager.stop();

        // 两边各自修改：本地 v2，远端 v3。
        {
            let connection = Connection::open(dirs.github.join("library.db")).unwrap();
            connection
                .execute("UPDATE t SET v = 'local-v2'", [])
                .unwrap();
        }
        {
            let connection = Connection::open(remote_root.join("github/library.db")).unwrap();
            connection
                .execute("UPDATE t SET v = 'remote-v3'", [])
                .unwrap();
        }

        let restarted = StorageManager::load(config_path, root.join("meta"), dirs.clone(), false);
        assert_eq!(read_value(&dirs.github.join("library.db")), "remote-v3");
        let conflict = fs::read_dir(&dirs.github)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().contains(".local-conflict-"))
            })
            .expect("应保留本地冲突副本");
        assert_eq!(read_value(&conflict), "local-v2");
        restarted.stop();
        drop(remote);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn test_remote_reports_bucket_status_and_rejects_bad_config() {
        let root = temp_dir("test-remote");
        let remote = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: root.join("github"),
                min_action_dir: root.join("min-action"),
                meta_dir: root.join("meta"),
            },
        )
        .unwrap();
        let remote_cfg = RemoteS3 {
            endpoint: remote.endpoint().to_string(),
            region: "us-east-1".to_string(),
            access_key: "key".to_string(),
            secret_key: "secret".to_string(),
            path_style: true,
        };
        let message = StorageManager::test_remote(&remote_cfg, "bucket").unwrap();
        assert!(message.contains("连接成功"), "{message}");
        let missing = StorageManager::test_remote(&remote_cfg, "missing-bucket").unwrap();
        assert!(missing.contains("尚不存在"), "{missing}");

        let bad = RemoteS3 {
            endpoint: "ftp://example.com".to_string(),
            ..remote_cfg
        };
        assert!(StorageManager::test_remote(&bad, "bucket").is_err());
        drop(remote);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn queued_attachment_delete_removes_remote_object_without_resurrection() {
        let root = temp_dir("queue-delete");
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(&dirs.min_action).unwrap();
        let remote_root = root.join("remote");
        fs::create_dir_all(remote_root.join("github")).unwrap();
        fs::create_dir_all(remote_root.join("min-action/attachments/5")).unwrap();
        make_database(&remote_root.join("github/library.db"), "db");
        make_database(&remote_root.join("min-action/data.db"), "db");
        fs::write(remote_root.join("min-action/attachments/5/a.png"), b"img").unwrap();
        let remote = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: remote_root.join("github"),
                min_action_dir: remote_root.join("min-action"),
                meta_dir: remote_root.join("meta"),
            },
        )
        .unwrap();
        let config_path = root.join("s3.json");
        save_config_to(&config_path, &remote_config(remote.endpoint(), "bucket")).unwrap();
        let manager = StorageManager::load(config_path, root.join("meta"), dirs.clone(), false);
        manager.sync_if_remote();
        let cached = dirs.min_action.join("attachments/5/a.png");
        assert!(cached.is_file());

        fs::remove_file(&cached).unwrap();
        manager.queue_object_delete("min-action/attachments/5/a.png".to_string());
        manager.sync_if_remote();

        assert!(
            !remote_root.join("min-action/attachments/5/a.png").exists(),
            "本地删除的附件应从远端移除"
        );
        assert!(
            !cached.exists(),
            "删除队列处理后不应把已删除的附件又拉回本地缓存"
        );
        manager.stop();
        drop(remote);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn fetch_object_to_restores_missing_local_cache_from_remote() {
        let root = temp_dir("fetch-cache");
        let dirs = DataDirs {
            github: root.join("github"),
            min_action: root.join("min-action"),
        };
        fs::create_dir_all(&dirs.github).unwrap();
        fs::create_dir_all(&dirs.min_action).unwrap();
        let remote_root = root.join("remote");
        fs::create_dir_all(remote_root.join("github")).unwrap();
        fs::create_dir_all(remote_root.join("min-action/attachments/5")).unwrap();
        make_database(&remote_root.join("github/library.db"), "db");
        make_database(&remote_root.join("min-action/data.db"), "db");
        fs::write(remote_root.join("min-action/attachments/5/a.png"), b"img").unwrap();
        let remote = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: remote_root.join("github"),
                min_action_dir: remote_root.join("min-action"),
                meta_dir: remote_root.join("meta"),
            },
        )
        .unwrap();
        let config_path = root.join("s3.json");
        save_config_to(&config_path, &remote_config(remote.endpoint(), "bucket")).unwrap();
        let manager = StorageManager::load(config_path, root.join("meta"), dirs.clone(), false);
        manager.sync_if_remote();
        let cached = dirs.min_action.join("attachments/5/a.png");
        assert!(cached.is_file());

        let object = manager
            .list_objects("min-action/attachments/")
            .unwrap()
            .into_iter()
            .find(|object| object.key == "min-action/attachments/5/a.png")
            .expect("远端应列出附件");
        assert_eq!(
            manager.cached_media_path("min-action/attachments/5/a.png", &object.etag),
            Some(cached.clone()),
            "已同步且 ETag 一致时应直接复用本地附件缓存"
        );
        assert!(
            manager
                .cached_media_path("min-action/attachments/5/a.png", "stale-etag")
                .is_none(),
            "ETag 不一致时不能复用旧缓存"
        );

        fs::remove_file(&cached).unwrap();
        assert!(
            manager
                .cached_media_path("min-action/attachments/5/a.png", &object.etag)
                .is_none(),
            "本地缓存文件缺失时不能复用"
        );
        assert!(
            manager
                .fetch_object_to("min-action/attachments/5/a.png", &cached)
                .unwrap(),
            "远端存在时应能从 S3 回源到本地缓存"
        );
        assert_eq!(fs::read(&cached).unwrap(), b"img");
        assert!(
            !manager
                .fetch_object_to(
                    "min-action/attachments/5/missing.png",
                    &dirs.min_action.join("attachments/5/missing.png")
                )
                .unwrap(),
            "远端也不存在时应返回 false"
        );

        manager.sync_if_remote();
        assert_eq!(fs::read(&cached).unwrap(), b"img");
        assert!(manager.status().last_error.is_none());
        manager.stop();
        drop(remote);
        fs::remove_dir_all(&root).ok();
    }
}
