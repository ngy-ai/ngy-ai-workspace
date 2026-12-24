//! 进程内嵌的 S3 兼容服务。
//!
//! 未配置远程 S3 时由它提供本地对象存储：监听 `127.0.0.1` 的随机端口，
//! 把对象键直接映射到本机数据目录（`github/…` 与 `min-action/…`），
//! 不额外复制一份文件：
//!
//! - `github/…`       → GitHub 收藏数据目录
//! - `min-action/…`   → 最小行动数据目录
//! - 其它键（如 `_sync/…`）→ 元数据目录
//!
//! 只实现本应用需要的 S3 API 子集：桶查询/创建、ListObjectsV2、对象
//! GET/HEAD/PUT/DELETE。服务只监听回环地址，不校验签名（客户端仍会签名，
//! 以便与远程 S3 共用同一套请求路径）。

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, SecondsFormat, Utc};

/// 对象键到本机目录的映射。
#[derive(Debug, Clone)]
pub struct EmbeddedRoots {
    /// GitHub 收藏数据目录（`github/…` 映射到这里）。
    pub github_dir: PathBuf,
    /// 最小行动数据目录（`min-action/…` 映射到这里）。
    pub min_action_dir: PathBuf,
    /// 元数据目录（`_sync/…` 等其它键映射到这里）。
    pub meta_dir: PathBuf,
}

/// 内嵌 S3 服务错误。
#[derive(Debug)]
pub enum EmbeddedError {
    /// 绑定端口或启动线程失败。
    Start(String),
}

impl std::fmt::Display for EmbeddedError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Start(reason) => write!(formatter, "无法启动内嵌 S3 服务：{reason}"),
        }
    }
}

impl std::error::Error for EmbeddedError {}

/// 正在运行的内嵌 S3 服务。
pub struct EmbeddedServer {
    address: SocketAddr,
    endpoint: String,
    shutdown: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for EmbeddedServer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EmbeddedServer")
            .field("endpoint", &self.endpoint)
            .finish()
    }
}

impl EmbeddedServer {
    /// 在回环地址的随机端口启动内嵌服务。
    ///
    /// # Errors
    ///
    /// 无法绑定端口或创建监听线程时返回 [`EmbeddedError::Start`]。
    pub fn start(bucket: &str, roots: EmbeddedRoots) -> Result<Self, EmbeddedError> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|error| EmbeddedError::Start(format!("绑定本地端口失败：{error}")))?;
        let address = listener
            .local_addr()
            .map_err(|error| EmbeddedError::Start(format!("读取本地端口失败：{error}")))?;
        let endpoint = format!("http://{address}");
        let shutdown = Arc::new(AtomicBool::new(false));
        let state = Arc::new(ServerState {
            bucket: bucket.to_string(),
            roots,
            counter: AtomicU64::new(0),
        });
        let thread_shutdown = shutdown.clone();
        let join = thread::Builder::new()
            .name("ngy-embedded-s3".to_string())
            .spawn(move || accept_loop(listener, state, thread_shutdown))
            .map_err(|error| EmbeddedError::Start(format!("启动监听线程失败：{error}")))?;
        Ok(Self {
            address,
            endpoint,
            shutdown,
            join: Some(join),
        })
    }

    /// 服务端点，例如 `http://127.0.0.1:51234`。
    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// 停止服务并等待监听线程退出。
    pub fn shutdown(&mut self) {
        if self.shutdown.swap(true, Ordering::SeqCst) {
            return;
        }
        // 连接一次自己，唤醒阻塞在 accept 的线程。
        let _ = TcpStream::connect(self.address);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for EmbeddedServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct ServerState {
    bucket: String,
    roots: EmbeddedRoots,
    counter: AtomicU64,
}

impl ServerState {
    /// 把对象键映射到本机路径；越界或非法键返回 `None`。
    fn resolve(&self, key: &str) -> Option<PathBuf> {
        resolve_key(&self.roots, key)
    }

    /// 列出与 `prefix` 匹配的对象键。
    fn list_keys(&self, prefix: &str) -> Vec<String> {
        let mut keys = Vec::new();
        let prefix = prefix.trim_start_matches('/');
        if prefix.is_empty() || prefix.starts_with("github") {
            collect_keys(&self.roots.github_dir, "github", &mut keys);
        }
        if prefix.is_empty() || prefix.starts_with("min-action") {
            collect_keys(&self.roots.min_action_dir, "min-action", &mut keys);
        }
        if prefix.is_empty() || !(prefix.starts_with("github") || prefix.starts_with("min-action"))
        {
            collect_keys(&self.roots.meta_dir, "", &mut keys);
        }
        keys.retain(|key| key.starts_with(prefix));
        keys.sort();
        keys
    }
}

/// 把对象键映射到内嵌存储的本机路径；越界或非法键返回 `None`。
///
/// 与 [`ServerState::resolve`] 共用同一套规则，供需要直接读取本机文件的调用方
/// （例如 S3 浏览页的内嵌媒体预览）复用，避免再维护一份路径映射。
pub fn resolve_key(roots: &EmbeddedRoots, key: &str) -> Option<PathBuf> {
    let key = key.trim_start_matches('/');
    let (root, rest) = if let Some(rest) = key.strip_prefix("github/") {
        (&roots.github_dir, rest)
    } else if let Some(rest) = key.strip_prefix("min-action/") {
        (&roots.min_action_dir, rest)
    } else {
        (&roots.meta_dir, key)
    };
    if rest.is_empty() {
        return None;
    }
    for segment in rest.split('/') {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.contains('\\')
            || segment.contains('\0')
            || segment.contains(':')
        {
            return None;
        }
    }
    Some(root.join(rest))
}

fn collect_keys(dir: &Path, key_prefix: &str, keys: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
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
        if file_type.is_dir() {
            let child_prefix = if key_prefix.is_empty() {
                name
            } else {
                format!("{key_prefix}/{name}")
            };
            collect_keys(&path, &child_prefix, keys);
        } else if file_type.is_file() {
            let key = if key_prefix.is_empty() {
                name
            } else {
                format!("{key_prefix}/{name}")
            };
            // 写入中的临时文件不属于对象。
            if !key.ends_with(".tmp") {
                keys.push(key);
            }
        }
    }
}

fn accept_loop(listener: TcpListener, state: Arc<ServerState>, shutdown: Arc<AtomicBool>) {
    for stream in listener.incoming() {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream else {
            continue;
        };
        let state = state.clone();
        let _ = thread::Builder::new()
            .name("ngy-embedded-s3-conn".to_string())
            .spawn(move || {
                let _ = handle_connection(stream, &state);
            });
    }
}

fn handle_connection(mut stream: TcpStream, state: &ServerState) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let Some(request) = read_request(&mut stream)? else {
        return Ok(());
    };
    let response = route(&request, state);
    write_response(&mut stream, &response)
}

struct Request {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<Request>> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end;
    loop {
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            if buffer.is_empty() {
                return Ok(None);
            }
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "请求头不完整",
            ));
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(position) = find_subslice(&buffer, b"\r\n\r\n") {
            header_end = position;
            break;
        }
        if buffer.len() > 64 * 1024 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "请求头过大",
            ));
        }
    }
    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_ascii_uppercase();
    let target = parts.next().unwrap_or_default().to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }

    if headers
        .get("expect")
        .is_some_and(|value| value.eq_ignore_ascii_case("100-continue"))
    {
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
        stream.flush()?;
    }

    let mut body = buffer[header_end + 4..].to_vec();
    let chunked = headers
        .get("transfer-encoding")
        .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"));
    if chunked {
        body = read_chunked_body(stream, body)?;
    } else if let Some(length) = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
    {
        while body.len() < length {
            let read = stream.read(&mut chunk)?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read]);
        }
        body.truncate(length);
    } else {
        body.clear();
    }

    let (path, query_text) = target
        .split_once('?')
        .map_or((target.as_str(), ""), |(path, query)| (path, query));
    // 兼容绝对 URI 形式的请求目标（http://host/path）。
    let path = if let Some(rest) = path
        .strip_prefix("http://")
        .or_else(|| path.strip_prefix("https://"))
    {
        rest.find('/').map_or("/", |index| &rest[index..])
    } else {
        path
    };
    let path = percent_decode(path);
    let mut query = HashMap::new();
    for pair in query_text.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        query.insert(
            percent_decode(&key.replace('+', " ")),
            percent_decode(&value.replace('+', " ")),
        );
    }
    Ok(Some(Request {
        method,
        path,
        query,
        headers,
        body,
    }))
}

fn read_chunked_body(stream: &mut TcpStream, mut pending: Vec<u8>) -> std::io::Result<Vec<u8>> {
    let mut body = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        // 读取一行块长度。
        let line_end = loop {
            if let Some(position) = find_subslice(&pending, b"\r\n") {
                break position;
            }
            let read = stream.read(&mut chunk)?;
            if read == 0 {
                return Ok(body);
            }
            pending.extend_from_slice(&chunk[..read]);
        };
        let line = String::from_utf8_lossy(&pending[..line_end]).to_string();
        pending.drain(..line_end + 2);
        let size_text = line.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(size_text, 16).unwrap_or(0);
        if size == 0 {
            // 丢弃结尾空行。
            break;
        }
        while pending.len() < size + 2 {
            let read = stream.read(&mut chunk)?;
            if read == 0 {
                break;
            }
            pending.extend_from_slice(&chunk[..read]);
        }
        let take = size.min(pending.len());
        body.extend_from_slice(&pending[..take]);
        let drain = (take + 2).min(pending.len());
        pending.drain(..drain);
    }
    Ok(body)
}

struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    fn new(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_string(), value.into()));
        self
    }

    fn body(mut self, body: Vec<u8>) -> Self {
        self.body = body;
        self
    }

    fn xml(status: u16, body: String) -> Self {
        Self::new(status)
            .header("Content-Type", "application/xml")
            .body(body.into_bytes())
    }

    fn error(status: u16, code: &str, message: &str, key: Option<&str>) -> Self {
        let key_part = key
            .map(|key| format!("<Key>{}</Key>", xml_escape(key)))
            .unwrap_or_default();
        Self::xml(
            status,
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
                 <Error><Code>{code}</Code><Message>{}</Message>{key_part}</Error>",
                xml_escape(message)
            ),
        )
    }
}

fn route(request: &Request, state: &ServerState) -> Response {
    let trimmed = request.path.trim_start_matches('/');
    if trimmed.is_empty() {
        return if request.method == "GET" {
            Response::xml(
                200,
                format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
                     <ListAllMyBucketsResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">\
                     <Buckets><Bucket><Name>{}</Name></Bucket></Buckets>\
                     </ListAllMyBucketsResult>",
                    xml_escape(&state.bucket)
                ),
            )
        } else {
            Response::error(405, "MethodNotAllowed", "不支持的方法", None)
        };
    }
    let (bucket, key) = trimmed
        .split_once('/')
        .map_or((trimmed, ""), |(bucket, key)| (bucket, key));
    if bucket != state.bucket {
        return Response::error(404, "NoSuchBucket", "桶不存在", None);
    }
    if key.is_empty() {
        return match request.method.as_str() {
            "HEAD" => Response::new(200),
            "PUT" => Response::new(200),
            "GET" => list_objects(request, state),
            "DELETE" => Response::new(204),
            _ => Response::error(405, "MethodNotAllowed", "不支持的方法", None),
        };
    }
    match request.method.as_str() {
        "PUT" => put_object(request, state, key),
        "GET" | "HEAD" => get_object(request, state, key),
        "DELETE" => delete_object(state, key),
        _ => Response::error(405, "MethodNotAllowed", "不支持的方法", Some(key)),
    }
}

fn list_objects(request: &Request, state: &ServerState) -> Response {
    let prefix = request.query.get("prefix").map_or("", String::as_str);
    let max_keys = request
        .query
        .get("max-keys")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1000)
        .clamp(1, 1000);
    let offset = request
        .query
        .get("continuation-token")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let keys = state.list_keys(prefix);
    let page: Vec<&String> = keys.iter().skip(offset).take(max_keys).collect();
    let is_truncated = offset + page.len() < keys.len();
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">",
    );
    xml.push_str(&format!(
        "<Name>{}</Name><Prefix>{}</Prefix><KeyCount>{}</KeyCount><MaxKeys>{}</MaxKeys><IsTruncated>{}</IsTruncated>",
        xml_escape(&state.bucket),
        xml_escape(prefix),
        page.len(),
        max_keys,
        if is_truncated { "true" } else { "false" }
    ));
    if is_truncated {
        xml.push_str(&format!(
            "<NextContinuationToken>{}</NextContinuationToken>",
            offset + page.len()
        ));
    }
    for key in page {
        let Some(path) = state.resolve(key) else {
            continue;
        };
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        xml.push_str(&format!(
            "<Contents><Key>{}</Key><LastModified>{}</LastModified><ETag>{}</ETag><Size>{}</Size><StorageClass>STANDARD</StorageClass></Contents>",
            xml_escape(key),
            iso_time(metadata.modified().ok()),
            xml_escape(&etag_for(&metadata)),
            metadata.len()
        ));
    }
    xml.push_str("</ListBucketResult>");
    Response::xml(200, xml)
}

fn put_object(request: &Request, state: &ServerState, key: &str) -> Response {
    let Some(path) = state.resolve(key) else {
        return Response::error(400, "InvalidArgument", "对象键不合法", Some(key));
    };
    let Some(parent) = path.parent() else {
        return Response::error(400, "InvalidArgument", "对象键不合法", Some(key));
    };
    if let Err(error) = fs::create_dir_all(parent) {
        return Response::error(500, "InternalError", &error.to_string(), Some(key));
    }
    let sequence = state.counter.fetch_add(1, Ordering::Relaxed);
    let temporary = path.with_file_name(format!(
        "{}.tmp-{}-{sequence}",
        path.file_name().map_or_else(
            || "object".to_string(),
            |name| name.to_string_lossy().to_string()
        ),
        std::process::id()
    ));
    let result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temporary)?;
        file.write_all(&request.body)?;
        file.flush()?;
        drop(file);
        fs::rename(&temporary, &path)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temporary);
        return Response::error(500, "InternalError", &error.to_string(), Some(key));
    }
    let metadata = fs::metadata(&path).ok();
    let etag = metadata.as_ref().map(etag_for).unwrap_or_default();
    Response::new(200)
        .header("ETag", etag)
        .header("Content-Length", "0")
}

fn get_object(request: &Request, state: &ServerState, key: &str) -> Response {
    let Some(path) = state.resolve(key) else {
        return Response::error(400, "InvalidArgument", "对象键不合法", Some(key));
    };
    let Ok(metadata) = fs::metadata(&path) else {
        return Response::error(404, "NoSuchKey", "对象不存在", Some(key));
    };
    if !metadata.is_file() {
        return Response::error(404, "NoSuchKey", "对象不存在", Some(key));
    }
    let etag = etag_for(&metadata);
    let last_modified = http_time(metadata.modified().ok());
    let total = metadata.len();
    let mut status = 200;
    let mut content_range = None;
    let mut start = 0u64;
    let mut end = total.saturating_sub(1);
    if let Some(range) = request
        .headers
        .get("range")
        .and_then(|value| parse_range(value, total))
    {
        start = range.0;
        end = range.1;
        status = 206;
        content_range = Some(format!("bytes {start}-{end}/{total}"));
    }
    let length = if total == 0 { 0 } else { end - start + 1 };
    let mut response = Response::new(status)
        .header("ETag", etag)
        .header("Last-Modified", last_modified)
        .header("Accept-Ranges", "bytes")
        .header("Content-Type", content_type_for(key))
        .header("Content-Length", length.to_string());
    if let Some(range) = content_range {
        response = response.header("Content-Range", range);
    }
    if request.method == "HEAD" {
        return response;
    }
    match read_range(&path, start, length) {
        Ok(bytes) => response.body(bytes),
        Err(error) => Response::error(500, "InternalError", &error.to_string(), Some(key)),
    }
}

fn delete_object(state: &ServerState, key: &str) -> Response {
    let Some(path) = state.resolve(key) else {
        return Response::error(400, "InvalidArgument", "对象键不合法", Some(key));
    };
    match fs::remove_file(&path) {
        Ok(()) => Response::new(204),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Response::new(204),
        Err(error) => Response::error(500, "InternalError", &error.to_string(), Some(key)),
    }
}

fn read_range(path: &Path, start: u64, length: u64) -> std::io::Result<Vec<u8>> {
    use std::io::{Seek, SeekFrom};
    let mut file = fs::File::open(path)?;
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = vec![0u8; usize::try_from(length).unwrap_or(0)];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn parse_range(value: &str, total: u64) -> Option<(u64, u64)> {
    let value = value.trim().strip_prefix("bytes=")?;
    let (start, end) = value.split_once('-')?;
    if total == 0 {
        return None;
    }
    if start.is_empty() {
        let suffix = end.parse::<u64>().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1));
    }
    let start = start.parse::<u64>().ok()?;
    if start >= total {
        return None;
    }
    let end = if end.is_empty() {
        total - 1
    } else {
        end.parse::<u64>().ok()?.min(total - 1)
    };
    (end >= start).then_some((start, end))
}

fn write_response(stream: &mut TcpStream, response: &Response) -> std::io::Result<()> {
    let reason = match response.status {
        200 => "OK",
        204 => "No Content",
        206 => "Partial Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        500 => "Internal Server Error",
        _ => "OK",
    };
    let mut head = format!("HTTP/1.1 {} {reason}\r\n", response.status);
    let mut has_length = false;
    for (name, value) in &response.headers {
        if name.eq_ignore_ascii_case("content-length") {
            has_length = true;
        }
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if !has_length {
        head.push_str(&format!("Content-Length: {}\r\n", response.body.len()));
    }
    head.push_str("Server: ngy-embedded-s3\r\nConnection: close\r\n\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}

fn etag_for(metadata: &fs::Metadata) -> String {
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos());
    format!("\"{:x}-{:x}\"", modified, metadata.len())
}

fn iso_time(time: Option<SystemTime>) -> String {
    time.map(DateTime::<Utc>::from)
        .unwrap_or_else(Utc::now)
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn http_time(time: Option<SystemTime>) -> String {
    time.map(DateTime::<Utc>::from)
        .unwrap_or_else(Utc::now)
        .format("%a, %d %b %Y %H:%M:%S GMT")
        .to_string()
}

fn content_type_for(key: &str) -> &'static str {
    let extension = Path::new(key)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg") => "audio/ogg",
        Some("m4a") => "audio/mp4",
        Some("flac") => "audio/flac",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mov") => "video/quicktime",
        Some("mkv") => "video/x-matroska",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

fn xml_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = hex_value(bytes[index + 1]);
            let low = hex_value(bytes[index + 2]);
            if let (Some(high), Some(low)) = (high, low) {
                decoded.push((high << 4) | low);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::s3::client::S3Client;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ngy-embedded-s3-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |value| value.as_nanos())
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn embedded_server_serves_basic_s3_operations() {
        let root = temp_dir("basic");
        let github = root.join("github");
        let min_action = root.join("min-action");
        let meta = root.join("meta");
        let server = EmbeddedServer::start(
            "ngy-ai-workspace",
            EmbeddedRoots {
                github_dir: github.clone(),
                min_action_dir: min_action.clone(),
                meta_dir: meta.clone(),
            },
        )
        .unwrap();
        let client = S3Client::from_parts(
            server.endpoint(),
            "us-east-1",
            "ngy-ai-workspace",
            "key",
            "secret",
            true,
            "",
            Duration::from_secs(5),
        )
        .unwrap();

        assert!(client.head_bucket().unwrap());
        assert!(client.head_object("github/library.db").unwrap().is_none());

        let put = client
            .put_object(
                "github/library.db",
                b"hello s3",
                Some("application/octet-stream"),
            )
            .unwrap();
        assert_eq!(put.size, 8);
        assert!(!put.etag.is_empty());
        assert_eq!(
            fs::read(github.join("library.db")).unwrap(),
            b"hello s3",
            "对象应直接落在 GitHub 数据目录"
        );

        let got = client.get_object("github/library.db").unwrap().unwrap();
        assert_eq!(got, b"hello s3");
        let head = client.head_object("github/library.db").unwrap().unwrap();
        assert_eq!(head.size, 8);
        assert_eq!(head.etag, put.etag);

        client
            .put_object("min-action/attachments/1/a.png", b"png", None)
            .unwrap();
        let listed = client.list_objects("").unwrap();
        let keys: Vec<&str> = listed.iter().map(|object| object.key.as_str()).collect();
        assert_eq!(
            keys,
            vec!["github/library.db", "min-action/attachments/1/a.png"]
        );
        let listed = client.list_objects("min-action/attachments/").unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].key, "min-action/attachments/1/a.png");

        client.delete_object("github/library.db").unwrap();
        assert!(client.get_object("github/library.db").unwrap().is_none());
        client.delete_object("github/library.db").unwrap();

        drop(server);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn embedded_server_rejects_path_traversal() {
        let root = temp_dir("traversal");
        let state = ServerState {
            bucket: "b".to_string(),
            roots: EmbeddedRoots {
                github_dir: root.join("github"),
                min_action_dir: root.join("min-action"),
                meta_dir: root.join("meta"),
            },
            counter: AtomicU64::new(0),
        };
        assert!(state.resolve("github/../secret").is_none());
        assert!(state.resolve("github/a/../../secret").is_none());
        assert!(state.resolve("github/\\secret").is_none());
        assert!(state.resolve("github/ok/file.png").is_some());
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn meta_objects_list_with_prefix_without_leading_slash() {
        let root = temp_dir("meta-prefix");
        let meta = root.join("meta");
        fs::create_dir_all(meta.join("workspace/github")).unwrap();
        fs::write(meta.join("workspace/github/note.txt"), b"hi").unwrap();
        let server = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: root.join("github"),
                min_action_dir: root.join("min-action"),
                meta_dir: meta,
            },
        )
        .unwrap();
        let client = S3Client::from_parts(
            server.endpoint(),
            "us-east-1",
            "bucket",
            "key",
            "secret",
            true,
            "workspace",
            Duration::from_secs(5),
        )
        .unwrap();
        let listed = client.list_objects("").unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].key, "github/note.txt");
        drop(server);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn embedded_server_supports_range_reads() {
        let root = temp_dir("range");
        let github = root.join("github");
        fs::create_dir_all(&github).unwrap();
        fs::write(github.join("blob.bin"), b"0123456789").unwrap();
        let server = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: github.clone(),
                min_action_dir: root.join("min-action"),
                meta_dir: root.join("meta"),
            },
        )
        .unwrap();
        let response = ureq::get(&format!("{}/bucket/github/blob.bin", server.endpoint()))
            .header("Range", "bytes=2-5")
            .call()
            .unwrap();
        assert_eq!(response.status().as_u16(), 206);
        let body = response.into_body().read_to_vec().unwrap();
        assert_eq!(body, b"2345");
        drop(server);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn range_parser_rejects_invalid_ranges() {
        assert_eq!(parse_range("bytes=0-0", 10), Some((0, 0)));
        assert_eq!(parse_range("bytes=-3", 10), Some((7, 9)));
        assert_eq!(parse_range("bytes=-0", 10), None);
        assert_eq!(parse_range("bytes=10-", 10), None);
        assert_eq!(parse_range("bytes=5-2", 10), None);
        assert_eq!(parse_range("items=0-1", 10), None);
        assert_eq!(parse_range("bytes=0-1", 0), None);
    }
}
