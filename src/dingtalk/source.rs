//! 定位本机钉钉数据目录、识别已登录账号、生成解密后的本地只读快照。
//!
//! 只读取钉钉原始目录，所有输出都写到工作台自己的缓存目录；钉钉的原始文件
//! 不会被修改。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use aes::Aes128;
use aes::cipher::KeyInit;
use aes::cipher::generic_array::GenericArray;
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};

use super::crypto;

/// 可供工作台使用的钉钉数据目录。
#[derive(Clone, Debug)]
pub struct ProfileLocation {
    /// 数据根目录（其下有 `log/`、`*_v3/` 等）。
    pub root: PathBuf,
    /// 当前账号的 profile 目录（含 `DBFiles/` 与 `user_config`）。
    pub profile_dir: PathBuf,
}

impl ProfileLocation {
    fn database_path(&self) -> PathBuf {
        self.profile_dir.join("DBFiles").join("dingtalk.db")
    }
}

/// 钉钉 logs 中用于识别当前登录账号的正则模式（不依赖 regex 库，手工扫描）。
const UID_MARKERS: [&str; 2] = ["real_uid=", "myOpenId="];

/// 找到本机最近活跃的钉钉 V3 数据目录。
pub fn locate_profile() -> Result<ProfileLocation> {
    if let Some(dir) = env_path("NGY_DINGTALK_PROFILE_DIR") {
        let profile_dir = normalize_profile_dir(&dir);
        if has_profile_files(&profile_dir) {
            let root = profile_dir
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default();
            return Ok(ProfileLocation { root, profile_dir });
        }
        bail!(
            "环境变量 NGY_DINGTALK_PROFILE_DIR 指向的目录不是有效的钉钉 profile：{}",
            dir.display()
        );
    }

    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let base = PathBuf::from(&appdata).join("DingTalk");
        if let Ok(redirect) = fs::read_to_string(base.join("redirectAppData.dat")) {
            let target = redirect
                .trim()
                .trim_matches('"')
                .trim_end_matches(['\\', '/']);
            if !target.is_empty() {
                let target = PathBuf::from(target);
                if target.is_dir() {
                    roots.push(target);
                }
            }
        }
        if base.is_dir() {
            roots.push(base);
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let base = PathBuf::from(local).join("DingTalk");
        if base.is_dir() {
            roots.push(base);
        }
    }
    if roots.is_empty() {
        bail!("未找到钉钉数据目录（%APPDATA%\\DingTalk 不存在），请先在本机登录钉钉");
    }

    let mut roots_seen: Vec<PathBuf> = Vec::new();
    let mut best: Option<(u64, ProfileLocation)> = None;
    for root in &roots {
        let canonical = fs::canonicalize(root).unwrap_or_else(|_| root.clone());
        if roots_seen.contains(&canonical) {
            continue;
        }
        roots_seen.push(canonical);

        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !name.contains("_v3") || !has_profile_files(&path) {
                continue;
            }
            let modified = file_mtime_ns(&path.join("DBFiles").join("dingtalk.db")).unwrap_or(0);
            let candidate = ProfileLocation {
                root: root.clone(),
                profile_dir: path,
            };
            match &best {
                Some((best_modified, _)) if *best_modified >= modified => {}
                _ => best = Some((modified, candidate)),
            }
        }
    }

    match best {
        Some((_, location)) => Ok(location),
        None => bail!(
            "未找到已登录的钉钉数据目录：在 {roots:?} 下没有发现包含 DBFiles\\dingtalk.db 的 *_v3 目录"
        ),
    }
}

/// 从钉钉文本日志里识别当前登录账号的纯数字 uid（`real_uid=...` / `myOpenId=...`）。
pub fn detect_uid(root: &Path) -> Result<String> {
    if let Ok(uid) = std::env::var("NGY_DINGTALK_UID") {
        let uid = uid.trim().to_string();
        if !uid.is_empty() && uid.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(uid);
        }
        if !uid.is_empty() {
            bail!("环境变量 NGY_DINGTALK_UID 不是纯数字：{uid}");
        }
    }

    let log_dir = root.join("log");
    let mut files: Vec<(u64, PathBuf)> = match fs::read_dir(&log_dir) {
        Ok(entries) => entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .filter(|p| {
                // .holmes 是压缩/二进制日志，无法按文本扫描
                !p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name.ends_with(".holmes"))
            })
            .filter_map(|p| {
                let meta = fs::metadata(&p).ok()?;
                if meta.len() > 16 << 20 {
                    return None;
                }
                Some((ns_to_u64(meta.modified().ok()?)?, p))
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.truncate(24);

    // uid -> (出现次数, 最近出现的文件序号)
    let mut hits: HashMap<String, (usize, usize)> = HashMap::new();
    for (index, (_, path)) in files.iter().enumerate() {
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut file_hits: HashMap<String, usize> = HashMap::new();
        for marker in UID_MARKERS {
            let mut rest = text.as_ref();
            while let Some(pos) = rest.find(marker) {
                let after = &rest[pos + marker.len()..];
                let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
                if digits.len() >= 5 && digits.len() <= 14 {
                    *file_hits.entry(digits).or_default() += 1;
                }
                rest = after;
            }
        }
        for (uid, count) in file_hits {
            let entry = hits.entry(uid).or_insert((0, usize::MAX));
            entry.0 += count;
            entry.1 = entry.1.min(index);
        }
    }

    let best = hits
        .into_iter()
        .max_by(|a, b| (a.1).0.cmp(&(b.1).0).then_with(|| (b.1).1.cmp(&(a.1).1)))
        .map(|(uid, _)| uid);
    match best {
        Some(uid) => Ok(uid),
        None => bail!(
            "无法从钉钉日志（{}）识别当前登录账号 UID；可设置环境变量 NGY_DINGTALK_UID 后重试",
            log_dir.display()
        ),
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
struct CacheMeta {
    uid: String,
    salt: String,
    source_db: String,
    db_len: u64,
    db_mtime_ns: u64,
    wal_len: u64,
    wal_mtime_ns: u64,
}

/// 确保存在与钉钉原始库同步的解密快照，返回可直接打开的 SQLite 文件路径。
///
/// 原始库（含 `-wal`）未变化时直接复用上次快照；变化时流式解密并原子替换。
pub fn ensure_snapshot(profile: &ProfileLocation, uid: &str) -> Result<PathBuf> {
    let salt = read_salt(&profile.profile_dir)?;
    let src_db = profile.database_path();
    let src_wal = with_suffix(&src_db, "-wal");
    let db_meta = fs::metadata(&src_db)
        .with_context(|| format!("读取钉钉数据库信息失败：{}", src_db.display()))?;
    let wal_meta = fs::metadata(&src_wal).ok();

    let meta = CacheMeta {
        uid: uid.to_string(),
        salt: salt.clone(),
        source_db: src_db.display().to_string(),
        db_len: db_meta.len(),
        db_mtime_ns: ns_to_u64(db_meta.modified()?).unwrap_or(0),
        wal_len: wal_meta.as_ref().map(fs::Metadata::len).unwrap_or(0),
        wal_mtime_ns: wal_meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(ns_to_u64)
            .unwrap_or(0),
    };

    let cache_dir = cache_dir();
    fs::create_dir_all(&cache_dir)
        .with_context(|| format!("创建缓存目录失败：{}", cache_dir.display()))?;

    let snapshot_db = cache_dir.join("snapshot.db");
    let snapshot_wal = with_suffix(&snapshot_db, "-wal");
    let snapshot_shm = with_suffix(&snapshot_db, "-shm");
    let meta_path = cache_dir.join("snapshot.meta");

    if snapshot_db.is_file() && read_meta(&meta_path).as_ref() == Some(&meta) {
        return Ok(snapshot_db);
    }

    let key = crypto::derive_key(uid, &salt);
    let cipher = Aes128::new(GenericArray::from_slice(&key));

    let db_part = cache_dir.join("snapshot.db.part");
    let _ = fs::remove_file(&db_part);
    crypto::decrypt_database(&cipher, &src_db, &db_part)
        .with_context(|| format!("解密钉钉数据库失败：{}", src_db.display()))?;
    replace_file(&db_part, &snapshot_db)?;

    // 旧的 WAL/SHM 必须清掉，避免与新的主库不匹配。
    let _ = fs::remove_file(&snapshot_wal);
    let _ = fs::remove_file(&snapshot_shm);
    if meta.wal_len >= crypto::WAL_HEADER_LEN as u64 {
        let wal_part = cache_dir.join("snapshot.db-wal.part");
        let _ = fs::remove_file(&wal_part);
        match crypto::decrypt_wal(&cipher, &src_wal, &wal_part) {
            Ok(()) => replace_file(&wal_part, &snapshot_wal)?,
            Err(_) => {
                // WAL 不可识别时直接丢弃；主库本身仍然可读（可能少最后若干条）。
                let _ = fs::remove_file(&wal_part);
            }
        }
    }

    let meta_part = cache_dir.join("snapshot.meta.part");
    fs::write(&meta_part, serde_json::to_vec(&meta)?)
        .with_context(|| format!("写入缓存元数据失败：{}", meta_part.display()))?;
    replace_file(&meta_part, &meta_path)?;

    Ok(snapshot_db)
}

fn read_meta(path: &Path) -> Option<CacheMeta> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn read_salt(profile_dir: &Path) -> Result<String> {
    let config_path = profile_dir.join("user_config");
    let raw = fs::read_to_string(&config_path)
        .with_context(|| format!("读取钉钉 user_config 失败：{}", config_path.display()))?;
    let compact: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = BASE64
        .decode(compact.as_bytes())
        .with_context(|| "解码钉钉 user_config（base64）失败")?;
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).with_context(|| "解析钉钉 user_config（JSON）失败")?;
    let salt = value
        .get("salt")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("钉钉 user_config 中缺少 salt 字段"))?;
    Ok(salt.to_string())
}

fn cache_dir() -> PathBuf {
    if let Some(dir) = env_path("NGY_DINGTALK_CACHE_DIR") {
        return dir;
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local)
            .join("ngy-ai-workspace")
            .join("dingtalk-cache");
    }
    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME") {
        return PathBuf::from(xdg)
            .join("ngy-ai-workspace")
            .join("dingtalk-cache");
    }
    std::env::temp_dir().join("ngy-ai-workspace-dingtalk-cache")
}

fn has_profile_files(dir: &Path) -> bool {
    dir.join("DBFiles").join("dingtalk.db").is_file() && dir.join("user_config").is_file()
}

/// `NGY_DINGTALK_PROFILE_DIR` 既可以指向 `*_v3` 目录，也可以指向其下的 `DBFiles`。
fn normalize_profile_dir(dir: &Path) -> PathBuf {
    if dir.join("DBFiles").is_dir() || dir.join("user_config").is_file() {
        return dir.to_path_buf();
    }
    if dir.file_name().and_then(|name| name.to_str()) == Some("DBFiles") {
        if let Some(parent) = dir.parent() {
            return parent.to_path_buf();
        }
    }
    dir.to_path_buf()
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn file_mtime_ns(path: &Path) -> Option<u64> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    Some(ns_to_u64(modified)?)
}

fn ns_to_u64(time: std::time::SystemTime) -> Option<u64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_nanos() as u64)
}

fn replace_file(from: &Path, to: &Path) -> Result<()> {
    let mut last_err = None;
    for _ in 0..5 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(err) => {
                last_err = Some(err);
                std::thread::sleep(Duration::from_millis(60));
            }
        }
    }
    let err = last_err.expect("loop ran at least once");
    Err(anyhow!(
        "替换文件失败（{} → {}）：{err}",
        from.display(),
        to.display()
    ))
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uid_marker_scan_reads_digits_after_marker() {
        let text = "info x real_uid=245416324@dingding y";
        let pos = text.find("real_uid=").unwrap();
        let after = &text[pos + "real_uid=".len()..];
        let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
        assert_eq!(digits, "245416324");
    }

    #[test]
    fn normalize_profile_dir_accepts_dbfiles_path() {
        let dir = std::env::temp_dir().join(format!("ngy-dt-normalize-{}", std::process::id()));
        let dbfiles = dir.join("DBFiles");
        fs::create_dir_all(&dbfiles).unwrap();
        let normalized = normalize_profile_dir(&dbfiles);
        assert_eq!(normalized, dir);
        let _ = fs::remove_dir_all(&dir);
    }
}
