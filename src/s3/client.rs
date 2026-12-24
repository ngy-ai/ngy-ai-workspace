//! 同步 S3 客户端。
//!
//! 基于项目已有的 `ureq` 与自实现的 AWS SigV4 签名，支持路径风格与虚拟主机风格，
//! 覆盖本应用需要的对象操作：查询/创建桶、列举对象（ListObjectsV2 分页）、
//! 读写/探测/删除对象。
//!
//! 请求在调用线程同步执行，调用方负责放到后台线程/任务里，避免阻塞界面。

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::s3::config::S3Config;
use crate::s3::sigv4::{self, EMPTY_SHA256, SigningRequest};

/// 单次列表请求最多返回的对象数。
const LIST_PAGE_SIZE: u32 = 1000;
/// 流式下载临时文件的递增序号，避免并发下载互相覆盖。
static DOWNLOAD_COUNTER: AtomicU64 = AtomicU64::new(0);

/// 对象元数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectInfo {
    /// 相对配置前缀的对象键。
    pub key: String,
    /// 字节数。
    pub size: u64,
    /// ETag（已去掉两端引号）。
    pub etag: String,
    /// 最后修改时间（ISO 8601 文本，服务端返回什么就保留什么）。
    pub last_modified: Option<String>,
}

/// S3 客户端错误。
#[derive(Debug)]
pub enum S3Error {
    /// 服务端返回了非 2xx。
    Http {
        method: String,
        url: String,
        status: u16,
        message: String,
    },
    /// 传输层失败（DNS、TLS、超时、连接被拒等）。
    Transport {
        method: String,
        url: String,
        reason: String,
    },
    /// 响应内容无法解析。
    Decode { message: String },
    /// 配置不合法。
    Config(String),
    /// 本地磁盘空间不足，无法完成缓存拉取或模式切换。
    DiskSpace(String),
}

impl std::fmt::Display for S3Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http {
                method,
                url,
                status,
                message,
            } => {
                if message.is_empty() {
                    write!(formatter, "S3 请求 {method} {url} 失败：HTTP {status}")
                } else {
                    write!(
                        formatter,
                        "S3 请求 {method} {url} 失败：HTTP {status}（{message}）"
                    )
                }
            }
            Self::Transport {
                method,
                url,
                reason,
            } => {
                write!(formatter, "无法连接 S3（{method} {url}）：{reason}")
            }
            Self::Decode { message } => write!(formatter, "无法解析 S3 响应：{message}"),
            Self::Config(message) => write!(formatter, "S3 配置错误：{message}"),
            Self::DiskSpace(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for S3Error {}

/// S3 客户端。
#[derive(Clone)]
pub struct S3Client {
    /// 规范化后的服务地址（不含末尾斜杠）。
    endpoint: String,
    scheme: String,
    /// 请求实际使用的 Host 头（虚拟主机风格下带 bucket 前缀）。
    host_header: String,
    /// 地址里自带的路径前缀（通常为空）。
    base_path: String,
    bucket: String,
    region: String,
    access_key: String,
    secret_key: String,
    path_style: bool,
    /// 规范化后的配置前缀（非空时以 `/` 结尾）。
    prefix: String,
    agent: ureq::Agent,
}

impl std::fmt::Debug for S3Client {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("S3Client")
            .field("endpoint", &self.endpoint())
            .field("bucket", &self.bucket)
            .field("prefix", &self.prefix)
            .finish()
    }
}

impl S3Client {
    /// 按远程配置构造客户端。
    ///
    /// # Errors
    ///
    /// 配置未启用远程、或地址不合法时返回 [`S3Error::Config`]。
    pub fn for_remote(config: &S3Config, timeout: Duration) -> Result<Self, S3Error> {
        let remote = config
            .remote
            .as_ref()
            .ok_or_else(|| S3Error::Config("尚未配置远程 S3".to_string()))?;
        Self::from_parts(
            &remote.endpoint,
            &remote.region,
            &config.bucket,
            &remote.access_key,
            &remote.secret_key,
            remote.path_style,
            &config.prefix,
            timeout,
        )
    }

    /// 直接按连接参数构造客户端（内嵌 S3 与测试也走这里）。
    ///
    /// # Errors
    ///
    /// 地址不是合法的 http/https URL 时返回 [`S3Error::Config`]。
    #[allow(clippy::too_many_arguments)]
    pub fn from_parts(
        endpoint: &str,
        region: &str,
        bucket: &str,
        access_key: &str,
        secret_key: &str,
        path_style: bool,
        prefix: &str,
        timeout: Duration,
    ) -> Result<Self, S3Error> {
        let parsed = url::Url::parse(endpoint)
            .map_err(|error| S3Error::Config(format!("地址不合法：{error}")))?;
        let scheme = parsed.scheme().to_string();
        if !matches!(scheme.as_str(), "http" | "https") {
            return Err(S3Error::Config(
                "地址必须以 http:// 或 https:// 开头".to_string(),
            ));
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| S3Error::Config("地址缺少主机名".to_string()))?
            .to_string();
        let port_suffix = parsed
            .port()
            .map(|port| format!(":{port}"))
            .unwrap_or_default();
        let host_header = if path_style {
            format!("{host}{port_suffix}")
        } else {
            format!("{bucket}.{host}{port_suffix}")
        };
        let base_path = parsed.path().trim_end_matches('/').to_string();
        let trimmed_prefix = prefix.trim_matches('/');
        let prefix = if trimmed_prefix.is_empty() {
            String::new()
        } else {
            format!("{trimmed_prefix}/")
        };
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            // 连接与等待响应头单独设短超时：即使传大文件给了很长的总超时，
            // 连不上或服务端无响应时也能尽快报错。
            .timeout_connect(Some(Duration::from_secs(5)))
            .timeout_recv_response(Some(Duration::from_secs(15)))
            .http_status_as_error(false)
            .build()
            .into();
        Ok(Self {
            endpoint: endpoint.trim_end_matches('/').to_string(),
            scheme,
            host_header,
            base_path,
            bucket: bucket.to_string(),
            region: region.to_string(),
            access_key: access_key.to_string(),
            secret_key: secret_key.to_string(),
            path_style,
            prefix,
            agent,
        })
    }

    /// 服务端点（不含末尾斜杠）。
    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// 桶名。
    #[must_use]
    pub fn bucket(&self) -> &str {
        &self.bucket
    }

    /// 判断桶是否存在。
    ///
    /// # Errors
    ///
    /// 网络错误或服务端返回非 200/404 时返回 [`S3Error`]。
    pub fn head_bucket(&self) -> Result<bool, S3Error> {
        let response = self.request("HEAD", &self.bucket_path(), &[], &[], None)?;
        match response.status {
            200 => Ok(true),
            404 => Ok(false),
            other => Err(self.http_error("HEAD", &self.bucket_url(""), other, &response.body)),
        }
    }

    /// 创建桶。已存在（409）也视为成功。
    ///
    /// # Errors
    ///
    /// 网络错误或创建失败时返回 [`S3Error`]。
    pub fn create_bucket(&self) -> Result<(), S3Error> {
        let body = if self.region == "us-east-1" {
            Vec::new()
        } else {
            format!(
                "<CreateBucketConfiguration xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">\
                 <LocationConstraint>{}</LocationConstraint></CreateBucketConfiguration>",
                self.region
            )
            .into_bytes()
        };
        let response = self.request(
            "PUT",
            &self.bucket_path(),
            &[],
            &[("Content-Type", "application/xml")],
            Some(&body),
        )?;
        match response.status {
            200 | 204 | 409 => Ok(()),
            other => Err(self.http_error("PUT", &self.bucket_url(""), other, &response.body)),
        }
    }

    /// 探测对象。不存在返回 `None`。
    ///
    /// # Errors
    ///
    /// 网络错误或服务端返回非 200/404 时返回 [`S3Error`]。
    pub fn head_object(&self, key: &str) -> Result<Option<ObjectInfo>, S3Error> {
        let full_key = self.full_key(key);
        let response = self.request("HEAD", &self.object_path(&full_key), &[], &[], None)?;
        match response.status {
            200 => Ok(Some(object_from_headers(key, &response.headers))),
            404 => Ok(None),
            other => Err(self.http_error(
                "HEAD",
                &self.object_url(&full_key, ""),
                other,
                &response.body,
            )),
        }
    }

    /// 读取对象。不存在返回 `None`。
    ///
    /// # Errors
    ///
    /// 网络错误、服务端错误或读取响应体失败时返回 [`S3Error`]。
    pub fn get_object(&self, key: &str) -> Result<Option<Vec<u8>>, S3Error> {
        let full_key = self.full_key(key);
        let response = self.request("GET", &self.object_path(&full_key), &[], &[], None)?;
        match response.status {
            200 => Ok(Some(response.body)),
            404 => Ok(None),
            other => Err(self.http_error(
                "GET",
                &self.object_url(&full_key, ""),
                other,
                &response.body,
            )),
        }
    }

    /// 把对象流式下载到本地文件，适合大视频等不宜整块读入内存的对象。
    ///
    /// 目标文件已存在时直接返回 `Ok(true)`，用于缓存场景；对象不存在返回 `Ok(false)`。
    ///
    /// # Errors
    ///
    /// 网络错误、服务端错误、读取响应体或写入本地文件失败时返回 [`S3Error`]。
    pub fn get_object_to_file(&self, key: &str, path: &Path) -> Result<bool, S3Error> {
        if path.is_file() {
            return Ok(true);
        }
        let full_key = self.full_key(key);
        let mut response = self.get_response(&full_key)?;
        let status = response.status().as_u16();
        match status {
            200 => {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|error| S3Error::Config(format!("创建缓存目录失败：{error}")))?;
                }
                let temporary = path.with_file_name(format!(
                    ".s3-download-{}-{}.tmp",
                    std::process::id(),
                    DOWNLOAD_COUNTER.fetch_add(1, Ordering::Relaxed)
                ));
                let result = (|| -> std::io::Result<()> {
                    let mut file = std::fs::File::create(&temporary)?;
                    let mut reader = response.body_mut().as_reader();
                    std::io::copy(&mut reader, &mut file)?;
                    drop(file);
                    if path.is_file() {
                        let _ = std::fs::remove_file(&temporary);
                        return Ok(());
                    }
                    std::fs::rename(&temporary, path)
                })();
                if let Err(error) = result {
                    let _ = std::fs::remove_file(&temporary);
                    return Err(S3Error::Config(format!("写入缓存文件失败：{error}")));
                }
                Ok(true)
            }
            404 => Ok(false),
            other => {
                let body = response
                    .body_mut()
                    .read_to_vec()
                    .map_err(|error| S3Error::Decode {
                        message: error.to_string(),
                    })?;
                Err(self.http_error("GET", &self.object_url(&full_key, ""), other, &body))
            }
        }
    }

    /// 只读取对象开头的 `max_bytes` 字节，用于大对象的预览。
    ///
    /// 对象不存在返回 `None`；空对象或服务端返回 416 时返回空列表。
    ///
    /// # Errors
    ///
    /// 网络错误、服务端错误或读取响应体失败时返回 [`S3Error`]。
    pub fn get_object_prefix(
        &self,
        key: &str,
        max_bytes: usize,
    ) -> Result<Option<Vec<u8>>, S3Error> {
        if max_bytes == 0 {
            return Ok(Some(Vec::new()));
        }
        let full_key = self.full_key(key);
        let range = format!("bytes=0-{}", max_bytes.saturating_sub(1));
        let response = self.request(
            "GET",
            &self.object_path(&full_key),
            &[],
            &[("Range", range.as_str())],
            None,
        )?;
        match response.status {
            200 | 206 => Ok(Some(response.body)),
            404 => Ok(None),
            416 => Ok(Some(Vec::new())),
            other => Err(self.http_error(
                "GET",
                &self.object_url(&full_key, ""),
                other,
                &response.body,
            )),
        }
    }

    /// 上传对象，返回服务端给出的元数据。
    ///
    /// # Errors
    ///
    /// 网络错误或服务端拒绝写入时返回 [`S3Error`]。
    pub fn put_object(
        &self,
        key: &str,
        body: &[u8],
        content_type: Option<&str>,
    ) -> Result<ObjectInfo, S3Error> {
        let full_key = self.full_key(key);
        let headers: Vec<(&str, &str)> = content_type
            .map(|value| vec![("Content-Type", value)])
            .unwrap_or_default();
        let response = self.request(
            "PUT",
            &self.object_path(&full_key),
            &[],
            &headers,
            Some(body),
        )?;
        if !(200..300).contains(&response.status) {
            return Err(self.http_error(
                "PUT",
                &self.object_url(&full_key, ""),
                response.status,
                &response.body,
            ));
        }
        let mut info = object_from_headers(key, &response.headers);
        info.size = body.len() as u64;
        Ok(info)
    }

    /// 删除对象。对象不存在也视为成功。
    ///
    /// # Errors
    ///
    /// 网络错误或服务端拒绝删除时返回 [`S3Error`]。
    pub fn delete_object(&self, key: &str) -> Result<(), S3Error> {
        let full_key = self.full_key(key);
        let response = self.request("DELETE", &self.object_path(&full_key), &[], &[], None)?;
        match response.status {
            200 | 204 | 404 => Ok(()),
            other => Err(self.http_error(
                "DELETE",
                &self.object_url(&full_key, ""),
                other,
                &response.body,
            )),
        }
    }

    /// 列举对象（自动翻页）。返回的键已去掉配置前缀。
    ///
    /// # Errors
    ///
    /// 网络错误、服务端错误或 XML 解析失败时返回 [`S3Error`]。
    pub fn list_objects(&self, prefix: &str) -> Result<Vec<ObjectInfo>, S3Error> {
        let full_prefix = format!("{}{}", self.prefix, prefix);
        let max_keys = LIST_PAGE_SIZE.to_string();
        let mut objects = Vec::new();
        let mut continuation: Option<String> = None;
        loop {
            let mut query: Vec<(&str, &str)> = vec![
                ("list-type", "2"),
                ("prefix", full_prefix.as_str()),
                ("max-keys", max_keys.as_str()),
            ];
            if let Some(token) = continuation.as_deref() {
                query.push(("continuation-token", token));
            }
            let response = self.request("GET", &self.bucket_path(), &query, &[], None)?;
            if !(200..300).contains(&response.status) {
                let canonical = sigv4::canonical_query(&query);
                return Err(self.http_error(
                    "GET",
                    &self.bucket_url(&canonical),
                    response.status,
                    &response.body,
                ));
            }
            let page = parse_list_objects(&response.body)?;
            for mut object in page.objects {
                if let Some(stripped) = object.key.strip_prefix(&self.prefix) {
                    object.key = stripped.to_string();
                    objects.push(object);
                }
            }
            if page.is_truncated {
                match page.next_continuation_token {
                    Some(token)
                        if !token.is_empty() && continuation.as_deref() != Some(token.as_str()) =>
                    {
                        continuation = Some(token);
                    }
                    _ => break,
                }
            } else {
                break;
            }
        }
        Ok(objects)
    }

    fn full_key(&self, key: &str) -> String {
        format!("{}{}", self.prefix, key.trim_start_matches('/'))
    }

    fn bucket_path(&self) -> String {
        if self.path_style {
            format!("{}/{}", self.base_path, self.bucket)
        } else if self.base_path.is_empty() {
            "/".to_string()
        } else {
            self.base_path.clone()
        }
    }

    fn object_path(&self, full_key: &str) -> String {
        if self.path_style {
            format!("{}/{}/{}", self.base_path, self.bucket, full_key)
        } else {
            format!("{}/{}", self.base_path, full_key)
        }
    }

    fn bucket_url(&self, canonical_query: &str) -> String {
        let path = sigv4::encode_path(&self.bucket_path());
        self.url(&path, canonical_query)
    }

    fn object_url(&self, full_key: &str, canonical_query: &str) -> String {
        let path = sigv4::encode_path(&self.object_path(full_key));
        self.url(&path, canonical_query)
    }

    fn url(&self, encoded_path: &str, canonical_query: &str) -> String {
        let mut url = format!("{}://{}{}", self.scheme, self.host_header, encoded_path);
        if !canonical_query.is_empty() {
            url.push('?');
            url.push_str(canonical_query);
        }
        url
    }

    /// 发起带签名的 GET 请求并返回未读取响应体的原始响应，供流式下载使用。
    fn get_response(&self, full_key: &str) -> Result<ureq::http::Response<ureq::Body>, S3Error> {
        let raw_path = self.object_path(full_key);
        let canonical_uri = sigv4::encode_path(&raw_path);
        let canonical_query = String::new();
        let url = self.url(&canonical_uri, &canonical_query);
        let payload_hash = EMPTY_SHA256.to_string();
        let signed = sigv4::sign(&SigningRequest {
            method: "GET",
            host: &self.host_header,
            canonical_uri: &canonical_uri,
            canonical_query: &canonical_query,
            payload_hash: &payload_hash,
            region: &self.region,
            access_key: &self.access_key,
            secret_key: &self.secret_key,
            now: chrono::Utc::now(),
            extra_headers: &[],
        });
        self.agent
            .get(&url)
            .header("x-amz-date", &signed.amz_date)
            .header("x-amz-content-sha256", &signed.payload_hash)
            .header("Authorization", &signed.authorization)
            .call()
            .map_err(|error| S3Error::Transport {
                method: "GET".to_string(),
                url,
                reason: error.to_string(),
            })
    }

    fn request(
        &self,
        method: &str,
        raw_path: &str,
        query: &[(&str, &str)],
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<RawResponse, S3Error> {
        let canonical_uri = sigv4::encode_path(raw_path);
        let canonical_query = sigv4::canonical_query(query);
        let url = self.url(&canonical_uri, &canonical_query);
        let payload_hash = match body {
            Some(bytes) if !bytes.is_empty() => sigv4::sha256_hex(bytes),
            _ => EMPTY_SHA256.to_string(),
        };
        let signed = sigv4::sign(&SigningRequest {
            method,
            host: &self.host_header,
            canonical_uri: &canonical_uri,
            canonical_query: &canonical_query,
            payload_hash: &payload_hash,
            region: &self.region,
            access_key: &self.access_key,
            secret_key: &self.secret_key,
            now: chrono::Utc::now(),
            extra_headers: &[],
        });
        let result = match method {
            "GET" => {
                let mut request = self
                    .agent
                    .get(&url)
                    .header("x-amz-date", &signed.amz_date)
                    .header("x-amz-content-sha256", &signed.payload_hash)
                    .header("Authorization", &signed.authorization);
                for (name, value) in headers {
                    request = request.header(*name, *value);
                }
                request.call()
            }
            "HEAD" => {
                let mut request = self
                    .agent
                    .head(&url)
                    .header("x-amz-date", &signed.amz_date)
                    .header("x-amz-content-sha256", &signed.payload_hash)
                    .header("Authorization", &signed.authorization);
                for (name, value) in headers {
                    request = request.header(*name, *value);
                }
                request.call()
            }
            "DELETE" => {
                let mut request = self
                    .agent
                    .delete(&url)
                    .header("x-amz-date", &signed.amz_date)
                    .header("x-amz-content-sha256", &signed.payload_hash)
                    .header("Authorization", &signed.authorization);
                for (name, value) in headers {
                    request = request.header(*name, *value);
                }
                request.call()
            }
            "PUT" => {
                let mut request = self
                    .agent
                    .put(&url)
                    .header("x-amz-date", &signed.amz_date)
                    .header("x-amz-content-sha256", &signed.payload_hash)
                    .header("Authorization", &signed.authorization);
                for (name, value) in headers {
                    request = request.header(*name, *value);
                }
                request.send(body.unwrap_or(&[]))
            }
            other => {
                return Err(S3Error::Config(format!("不支持的请求方法：{other}")));
            }
        };
        let mut response = match result {
            Ok(response) => response,
            Err(error) => {
                return Err(S3Error::Transport {
                    method: method.to_string(),
                    url,
                    reason: error.to_string(),
                });
            }
        };
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let body = if method == "HEAD" {
            Vec::new()
        } else {
            response
                .body_mut()
                .read_to_vec()
                .map_err(|error| S3Error::Decode {
                    message: error.to_string(),
                })?
        };
        Ok(RawResponse {
            status,
            headers,
            body,
        })
    }

    fn http_error(&self, method: &str, url: &str, status: u16, body: &[u8]) -> S3Error {
        let text = String::from_utf8_lossy(body);
        S3Error::Http {
            method: method.to_string(),
            url: url.to_string(),
            status,
            message: extract_s3_message(&text),
        }
    }
}

struct RawResponse {
    status: u16,
    headers: ureq::http::HeaderMap,
    body: Vec<u8>,
}

fn object_from_headers(key: &str, headers: &ureq::http::HeaderMap) -> ObjectInfo {
    let size = header_string(headers, "content-length")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    ObjectInfo {
        key: key.to_string(),
        size,
        etag: header_string(headers, "etag").unwrap_or_default(),
        last_modified: header_string(headers, "last-modified"),
    }
}

fn header_string(headers: &ureq::http::HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().trim_matches('"').to_string())
}

fn extract_s3_message(body: &str) -> String {
    if let Some(start) = body.find("<Message>") {
        if let Some(end) = body[start + 9..].find("</Message>") {
            return body[start + 9..start + 9 + end].to_string();
        }
    }
    let excerpt: String = body.chars().take(160).collect();
    excerpt.trim().to_string()
}

struct ListPage {
    objects: Vec<ObjectInfo>,
    is_truncated: bool,
    next_continuation_token: Option<String>,
}

fn parse_list_objects(body: &[u8]) -> Result<ListPage, S3Error> {
    let mut reader = Reader::from_reader(body);
    reader.config_mut().trim_text(true);
    let mut buffer = Vec::new();
    let mut objects = Vec::new();
    let mut is_truncated = false;
    let mut next_continuation_token = None;
    let mut current: Option<ObjectInfo> = None;
    let mut field: Option<String> = None;
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) => {
                let name = String::from_utf8_lossy(element.local_name().as_ref()).to_string();
                if name == "Contents" {
                    current = Some(ObjectInfo {
                        key: String::new(),
                        size: 0,
                        etag: String::new(),
                        last_modified: None,
                    });
                } else {
                    field = Some(name);
                }
            }
            Ok(Event::Text(text)) => {
                let decoded = text
                    .decode()
                    .map_err(|error| S3Error::Decode {
                        message: error.to_string(),
                    })?
                    .to_string();
                let value = quick_xml::escape::unescape(&decoded)
                    .map(|value| value.into_owned())
                    .unwrap_or(decoded);
                match field.as_deref() {
                    Some("Key") => {
                        if let Some(object) = current.as_mut() {
                            object.key = value;
                        }
                    }
                    Some("ETag") => {
                        if let Some(object) = current.as_mut() {
                            object.etag = value.trim_matches('"').to_string();
                        }
                    }
                    Some("Size") => {
                        if let Some(object) = current.as_mut() {
                            object.size = value.parse().unwrap_or(0);
                        }
                    }
                    Some("LastModified") => {
                        if let Some(object) = current.as_mut() {
                            object.last_modified = Some(value);
                        }
                    }
                    Some("IsTruncated") => {
                        is_truncated = value.eq_ignore_ascii_case("true");
                    }
                    Some("NextContinuationToken") => {
                        next_continuation_token = Some(value);
                    }
                    _ => {}
                }
            }
            Ok(Event::End(element)) => {
                let name = String::from_utf8_lossy(element.local_name().as_ref()).to_string();
                if name == "Contents" {
                    if let Some(object) = current.take() {
                        objects.push(object);
                    }
                }
                field = None;
            }
            Ok(Event::Eof) => break,
            Err(error) => {
                return Err(S3Error::Decode {
                    message: error.to_string(),
                });
            }
            _ => {}
        }
        buffer.clear();
    }
    Ok(ListPage {
        objects,
        is_truncated,
        next_continuation_token,
    })
}
