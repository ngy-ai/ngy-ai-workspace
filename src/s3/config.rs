//! S3 存储配置。
//!
//! 配置文件固定放在应用配置目录（`s3.json`），不随数据目录迁移：
//! 无论数据在本地还是远程，程序启动时都要先知道「去哪里连 S3」。
//!
//! 未配置 `remote` 时使用内嵌 S3 服务（本地模式）；配置后以远程 S3 为权威。

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::shared::store;

/// 默认 bucket 名。内嵌 S3 与远程 S3 都使用它，远程可另行填写。
pub const DEFAULT_BUCKET: &str = "ngy-ai-workspace";

/// 默认区域。
pub const DEFAULT_REGION: &str = "us-east-1";

/// S3 配置文件。
const CONFIG_FILE: &str = "s3.json";

/// 远程 S3 连接参数。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteS3 {
    /// S3 服务地址，如 `https://s3.example.com` 或 `http://127.0.0.1:9000`。
    pub endpoint: String,
    /// 区域名，例如 `us-east-1`。
    #[serde(default = "default_region")]
    pub region: String,
    /// Access Key。
    pub access_key: String,
    /// Secret Key。
    pub secret_key: String,
    /// 是否使用路径风格（`endpoint/bucket/key`）。MinIO / RustFS 等自建服务通常需要。
    #[serde(default = "default_path_style")]
    pub path_style: bool,
}

impl std::fmt::Debug for RemoteS3 {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RemoteS3")
            .field("endpoint", &self.endpoint)
            .field("region", &self.region)
            .field("access_key", &self.access_key)
            .field("secret_key", &"***")
            .field("path_style", &self.path_style)
            .finish()
    }
}

impl Default for RemoteS3 {
    fn default() -> Self {
        Self {
            endpoint: String::new(),
            region: default_region(),
            access_key: String::new(),
            secret_key: String::new(),
            path_style: default_path_style(),
        }
    }
}

/// S3 存储配置。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct S3Config {
    /// 远程 S3。`None` 表示使用内嵌 S3 服务。
    pub remote: Option<RemoteS3>,
    /// 桶名。内嵌与远程共用。
    pub bucket: String,
    /// 对象键前缀（可空），用于把本应用的数据与同桶其他数据隔开。
    pub prefix: String,
}

impl Default for S3Config {
    fn default() -> Self {
        Self {
            remote: None,
            bucket: DEFAULT_BUCKET.to_string(),
            prefix: String::new(),
        }
    }
}

impl S3Config {
    /// 清洗并校验配置，返回可直接使用的规范形式。
    ///
    /// # Errors
    ///
    /// 地址、桶名、区域或密钥不合法时返回 [`ConfigError::Invalid`]。
    pub fn normalized(&self) -> Result<Self, ConfigError> {
        let bucket = self.bucket.trim().to_string();
        validate_bucket(&bucket)?;
        let prefix = normalize_prefix(&self.prefix)?;
        let remote = match &self.remote {
            Some(remote) => Some(remote.normalized()?),
            None => None,
        };
        Ok(Self {
            remote,
            bucket,
            prefix,
        })
    }

    /// 规范化后的对象前缀（非空时保证以 `/` 结尾）。
    #[must_use]
    pub fn prefix_root(&self) -> String {
        let trimmed = self.prefix.trim_matches('/');
        if trimmed.is_empty() {
            String::new()
        } else {
            format!("{trimmed}/")
        }
    }

    /// 是否处于远程模式。
    #[must_use]
    pub fn is_remote(&self) -> bool {
        self.remote.is_some()
    }
}

impl RemoteS3 {
    /// 清洗并校验远程配置。
    ///
    /// # Errors
    ///
    /// 地址不是 http/https、缺少主机名、密钥为空时返回 [`ConfigError::Invalid`]。
    pub fn normalized(&self) -> Result<Self, ConfigError> {
        let endpoint = self.endpoint.trim().trim_end_matches('/').to_string();
        if endpoint.is_empty() {
            return Err(ConfigError::Invalid("远程 S3 地址不能为空".to_string()));
        }
        let parsed = url::Url::parse(&endpoint)
            .map_err(|error| ConfigError::Invalid(format!("远程 S3 地址不合法：{error}")))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(ConfigError::Invalid(
                "远程 S3 地址必须以 http:// 或 https:// 开头".to_string(),
            ));
        }
        if parsed.host_str().is_none() {
            return Err(ConfigError::Invalid("远程 S3 地址缺少主机名".to_string()));
        }
        if parsed.query().is_some() || parsed.fragment().is_some() {
            return Err(ConfigError::Invalid(
                "远程 S3 地址不能带查询参数或锚点".to_string(),
            ));
        }
        let region = self.region.trim().to_string();
        if region.is_empty() {
            return Err(ConfigError::Invalid("区域不能为空".to_string()));
        }
        let access_key = self.access_key.trim().to_string();
        if access_key.is_empty() {
            return Err(ConfigError::Invalid("Access Key 不能为空".to_string()));
        }
        if self.secret_key.trim().is_empty() {
            return Err(ConfigError::Invalid("Secret Key 不能为空".to_string()));
        }
        Ok(Self {
            endpoint,
            region,
            access_key,
            secret_key: self.secret_key.trim().to_string(),
            path_style: self.path_style,
        })
    }
}

fn default_region() -> String {
    DEFAULT_REGION.to_string()
}

fn default_path_style() -> bool {
    true
}

fn validate_bucket(bucket: &str) -> Result<(), ConfigError> {
    if bucket.is_empty() {
        return Err(ConfigError::Invalid("Bucket 不能为空".to_string()));
    }
    if bucket.len() > 63 {
        return Err(ConfigError::Invalid(
            "Bucket 长度不能超过 63 个字符".to_string(),
        ));
    }
    if bucket.contains('/') || bucket.contains('\\') {
        return Err(ConfigError::Invalid(
            "Bucket 不能包含路径分隔符".to_string(),
        ));
    }
    if bucket
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(ConfigError::Invalid(
            "Bucket 不能包含空白或控制字符".to_string(),
        ));
    }
    Ok(())
}

fn normalize_prefix(prefix: &str) -> Result<String, ConfigError> {
    let trimmed = prefix.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    for segment in trimmed.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(ConfigError::Invalid(
                "前缀不能包含空段、`.` 或 `..`".to_string(),
            ));
        }
    }
    Ok(trimmed.to_string())
}

/// 配置文件路径。
#[must_use]
pub fn config_path() -> PathBuf {
    store::config_dir().join(CONFIG_FILE)
}

/// 从指定文件读取配置；文件缺失或损坏时回退默认配置（内嵌 S3）。
#[must_use]
pub fn load_config_from(path: &Path) -> S3Config {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<S3Config>(&text).ok())
        .unwrap_or_default()
}

/// 读取当前配置。
#[must_use]
pub fn load_config() -> S3Config {
    load_config_from(&config_path())
}

/// 把配置写到指定文件（先写临时文件再替换）。
///
/// # Errors
///
/// 目录创建、写入或替换失败时返回 [`ConfigError::Write`]。
pub fn save_config_to(path: &Path, config: &S3Config) -> Result<(), ConfigError> {
    let config = config.normalized()?;
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|error| ConfigError::Write {
            path: parent.display().to_string(),
            reason: error.to_string(),
        })?;
    }
    let text = serde_json::to_string_pretty(&config).map_err(|error| ConfigError::Write {
        path: path.display().to_string(),
        reason: error.to_string(),
    })?;
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, text).map_err(|error| ConfigError::Write {
        path: temporary.display().to_string(),
        reason: error.to_string(),
    })?;
    if path.exists() {
        fs::remove_file(path).map_err(|error| ConfigError::Write {
            path: path.display().to_string(),
            reason: error.to_string(),
        })?;
    }
    fs::rename(&temporary, path).map_err(|error| ConfigError::Write {
        path: path.display().to_string(),
        reason: error.to_string(),
    })?;
    Ok(())
}

/// 保存当前配置。
///
/// # Errors
///
/// 校验或写入失败时返回 [`ConfigError`]。
pub fn save_config(config: &S3Config) -> Result<(), ConfigError> {
    save_config_to(&config_path(), config)
}

/// 配置错误。
#[derive(Debug)]
pub enum ConfigError {
    /// 配置内容不合法。
    Invalid(String),
    /// 写入配置失败。
    Write { path: String, reason: String },
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(message) => write!(formatter, "{message}"),
            Self::Write { path, reason } => write!(formatter, "无法保存 S3 配置 {path}：{reason}"),
        }
    }
}

impl std::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ngy-s3-config-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |value| value.as_nanos())
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn default_config_uses_embedded_s3() {
        let config = S3Config::default();
        assert!(config.remote.is_none());
        assert_eq!(config.bucket, DEFAULT_BUCKET);
        assert!(config.prefix.is_empty());
        assert_eq!(config.normalized().unwrap(), config);
    }

    #[test]
    fn remote_config_round_trips_and_masks_secret_in_debug() {
        let dir = temp_dir("roundtrip");
        let path = dir.join(CONFIG_FILE);
        let config = S3Config {
            remote: Some(RemoteS3 {
                endpoint: "https://s3.example.com/".to_string(),
                region: "eu-west-1".to_string(),
                access_key: "key".to_string(),
                secret_key: "very-secret".to_string(),
                path_style: true,
            }),
            bucket: "my-bucket".to_string(),
            prefix: "/workspace/".to_string(),
        };
        save_config_to(&path, &config).unwrap();
        let loaded = load_config_from(&path);
        assert_eq!(loaded.bucket, "my-bucket");
        assert_eq!(loaded.prefix, "workspace");
        assert_eq!(
            loaded.remote.as_ref().unwrap().endpoint,
            "https://s3.example.com"
        );
        let debug = format!("{:?}", loaded.remote.unwrap());
        assert!(debug.contains("***"), "{debug}");
        assert!(!debug.contains("very-secret"), "{debug}");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn invalid_configs_are_rejected() {
        let mut remote = RemoteS3 {
            endpoint: "ftp://example.com".to_string(),
            access_key: "key".to_string(),
            secret_key: "secret".to_string(),
            ..RemoteS3::default()
        };
        assert!(remote.normalized().is_err());
        remote.endpoint = "https://s3.example.com".to_string();
        remote.access_key.clear();
        assert!(remote.normalized().is_err());
        let config = S3Config {
            bucket: "bad/bucket".to_string(),
            ..S3Config::default()
        };
        assert!(config.normalized().is_err());
        let config = S3Config {
            prefix: "a/../b".to_string(),
            ..S3Config::default()
        };
        assert!(config.normalized().is_err());
    }

    #[test]
    fn prefix_root_adds_a_single_trailing_slash() {
        let mut config = S3Config::default();
        assert_eq!(config.prefix_root(), "");
        config.prefix = "team/workspace".to_string();
        assert_eq!(config.prefix_root(), "team/workspace/");
    }
}
