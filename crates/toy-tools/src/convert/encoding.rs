//! Base64、Hex、URL 编解码与 UUID 生成。

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;

pub(crate) fn base64_encode(input: &str) -> String {
    BASE64.encode(input.as_bytes())
}

pub(crate) fn base64_decode(input: &str) -> Result<String, String> {
    let compact: String = input.chars().filter(|ch| !ch.is_whitespace()).collect();
    let bytes = BASE64
        .decode(compact.as_bytes())
        .map_err(|_| "不是有效的 Base64 字符串".to_string())?;
    String::from_utf8(bytes).map_err(|_| "解码结果不是有效的 UTF-8 文本".to_string())
}

pub(crate) fn hex_encode(input: &str) -> String {
    hex::encode(input.as_bytes())
}

pub(crate) fn hex_decode(input: &str) -> Result<String, String> {
    let compact: String = input.chars().filter(|ch| !ch.is_whitespace()).collect();
    let digits = compact
        .strip_prefix("0x")
        .or_else(|| compact.strip_prefix("0X"))
        .unwrap_or(&compact);
    let bytes = hex::decode(digits).map_err(|_| "不是有效的十六进制字符串".to_string())?;
    String::from_utf8(bytes).map_err(|_| "解码结果不是有效的 UTF-8 文本".to_string())
}

pub(crate) fn url_encode(input: &str) -> String {
    urlencoding::encode(input).into_owned()
}

pub(crate) fn url_decode(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let valid = bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
                && bytes.get(i + 2).is_some_and(u8::is_ascii_hexdigit);
            if !valid {
                return Err("非法的百分号编码".to_string());
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    urlencoding::decode(input)
        .map(|decoded| decoded.into_owned())
        .map_err(|_| "非法的百分号编码".to_string())
}

pub(crate) fn uuid_v4() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrips_unicode_and_tolerates_whitespace() {
        let encoded = base64_encode("你好，DevTools 😀");
        assert_eq!(
            base64_decode(&format!("{encoded}\n")).unwrap(),
            "你好，DevTools 😀"
        );
        assert!(base64_decode("%%%").is_err());
    }

    #[test]
    fn hex_roundtrips_unicode_and_accepts_prefix_and_spaces() {
        let encoded = hex_encode("中文 abc");
        assert_eq!(hex_decode(&format!("0x {encoded}")).unwrap(), "中文 abc");
        assert!(hex_decode("abc").is_err());
        assert!(hex_decode("zz").is_err());
    }

    #[test]
    fn url_roundtrips_and_reports_bad_percent_escape() {
        let encoded = url_encode("a b/c?x=中文");
        assert_eq!(url_decode(&encoded).unwrap(), "a b/c?x=中文");
        assert!(url_decode("%ZZ").is_err());
    }

    #[test]
    fn uuid_is_a_random_v4_value() {
        let first = uuid::Uuid::parse_str(&uuid_v4()).expect("生成的 UUID 应可解析");
        let second = uuid::Uuid::parse_str(&uuid_v4()).expect("生成的 UUID 应可解析");
        assert_eq!(first.get_version_num(), 4);
        assert_ne!(first, second);
    }
}
