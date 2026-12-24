//! AWS Signature Version 4（S3 路径风格）请求签名。
//!
//! 只实现本应用用到的子集：固定签名头 `host`、`x-amz-content-sha256`、
//! `x-amz-date`，服务固定为 `s3`。签名结果既用于远程 S3，也用于内嵌 S3
//! （内嵌服务不校验签名，但走同一条客户端路径，保证行为一致）。

use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

/// 空请求体的 SHA-256（十六进制）。
pub const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// 签名所需的请求信息。
#[derive(Debug, Clone, Copy)]
pub struct SigningRequest<'a> {
    /// HTTP 方法，例如 `GET` / `PUT` / `HEAD` / `DELETE`。
    pub method: &'a str,
    /// `Host` 头的值（含端口时按 HTTP 规范带端口）。
    pub host: &'a str,
    /// 已按 S3 规则编码的规范 URI（以 `/` 开头，斜杠不编码）。
    pub canonical_uri: &'a str,
    /// 已按 S3 规则编码并排序的规范查询串（不含 `?`）。
    pub canonical_query: &'a str,
    /// 请求体的 SHA-256（十六进制）。
    pub payload_hash: &'a str,
    /// 区域。
    pub region: &'a str,
    /// Access Key。
    pub access_key: &'a str,
    /// Secret Key。
    pub secret_key: &'a str,
    /// 请求时间（UTC）。
    pub now: DateTime<Utc>,
    /// 额外参与签名的请求头（名称需为小写，例如 `range`）。
    pub extra_headers: &'a [(&'a str, &'a str)],
}

/// 签名后需要附加到请求上的头。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    /// `Authorization` 头的值。
    pub authorization: String,
    /// `x-amz-date` 头的值。
    pub amz_date: String,
    /// `x-amz-content-sha256` 头的值。
    pub payload_hash: String,
}

/// 计算 SigV4 签名。
#[must_use]
pub fn sign(request: &SigningRequest<'_>) -> Signed {
    let amz_date = request.now.format("%Y%m%dT%H%M%SZ").to_string();
    let date = request.now.format("%Y%m%d").to_string();
    let scope = format!("{date}/{}/s3/aws4_request", request.region);
    let mut headers: Vec<(&str, &str)> = vec![
        ("host", request.host),
        ("x-amz-content-sha256", request.payload_hash),
        ("x-amz-date", amz_date.as_str()),
    ];
    headers.extend_from_slice(request.extra_headers);
    headers.sort_by(|left, right| left.0.cmp(right.0));
    headers.dedup_by(|left, right| left.0 == right.0);
    let signed_headers = headers
        .iter()
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(";");
    let canonical_headers = headers
        .iter()
        .map(|(name, value)| format!("{name}:{value}\n"))
        .collect::<String>();
    let canonical_request = format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        request.method,
        request.canonical_uri,
        request.canonical_query,
        canonical_headers,
        signed_headers,
        request.payload_hash
    );
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );
    let signing_key = signing_key(request.secret_key, &date, request.region);
    let signature = hex::encode(hmac_sha256(&signing_key, string_to_sign.as_bytes()));
    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
        request.access_key
    );
    Signed {
        authorization,
        amz_date,
        payload_hash: request.payload_hash.to_string(),
    }
}

fn signing_key(secret_key: &str, date: &str, region: &str) -> Vec<u8> {
    let date_key = hmac_sha256(format!("AWS4{secret_key}").as_bytes(), date.as_bytes());
    let region_key = hmac_sha256(&date_key, region.as_bytes());
    let service_key = hmac_sha256(&region_key, b"s3");
    hmac_sha256(&service_key, b"aws4_request")
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC 接受任意长度密钥");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

/// 字节的 SHA-256 十六进制摘要。
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex::encode(digest)
}

/// 按 S3 规则编码 URI 路径：保留 `/` 作为分隔符，其余段按 RFC 3986 编码。
#[must_use]
pub fn encode_path(path: &str) -> String {
    path.split('/')
        .map(encode_component)
        .collect::<Vec<_>>()
        .join("/")
}

/// 按 RFC 3986 编码单个路径段或查询参数（空格编码为 `%20`）。
#[must_use]
pub fn encode_component(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(char::from(byte));
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// 生成规范查询串：键值分别编码，按键、再按值排序，用 `&` 连接。
#[must_use]
pub fn canonical_query(pairs: &[(&str, &str)]) -> String {
    let mut encoded: Vec<(String, String)> = pairs
        .iter()
        .map(|(key, value)| (encode_component(key), encode_component(value)))
        .collect();
    encoded.sort();
    encoded
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone as _;

    /// AWS 文档「GET Object」示例的签名结果。
    ///
    /// 参考：Amazon S3 API Reference — Signature Calculations for the Authorization
    /// Header: Transferring Payload in a Single Chunk，Example: GET Object。
    #[test]
    fn matches_the_aws_get_object_example() {
        let now = Utc.with_ymd_and_hms(2013, 5, 24, 0, 0, 0).unwrap();
        let signed = sign(&SigningRequest {
            method: "GET",
            host: "examplebucket.s3.amazonaws.com",
            canonical_uri: "/test.txt",
            canonical_query: "",
            payload_hash: EMPTY_SHA256,
            region: "us-east-1",
            access_key: "AKIAIOSFODNN7EXAMPLE",
            secret_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            now,
            extra_headers: &[("range", "bytes=0-9")],
        });
        assert_eq!(signed.amz_date, "20130524T000000Z");
        assert!(
            signed.authorization.ends_with(
                "Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
            ),
            "{}",
            signed.authorization
        );
        assert!(
            signed
                .authorization
                .contains("Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request")
        );
        assert!(
            signed
                .authorization
                .contains("SignedHeaders=host;range;x-amz-content-sha256;x-amz-date")
        );
    }

    #[test]
    fn empty_body_hash_matches_sha256() {
        assert_eq!(sha256_hex(b""), EMPTY_SHA256);
    }

    #[test]
    fn paths_and_queries_are_encoded_per_s3_rules() {
        assert_eq!(
            encode_path("/bucket/中文 文件/a+b.txt"),
            "/bucket/%E4%B8%AD%E6%96%87%20%E6%96%87%E4%BB%B6/a%2Bb.txt"
        );
        assert_eq!(
            canonical_query(&[("prefix", "a b/"), ("list-type", "2")]),
            "list-type=2&prefix=a%20b%2F"
        );
    }
}
