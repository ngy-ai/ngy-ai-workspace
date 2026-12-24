//! JSON 与文本转义转换。
//!
//! 格式化 / 压缩会先解析 JSON；Unicode、转义和换行转换按文本处理，不要求输入
//! 是合法 JSON，便于处理日志、字符串字面量和半成品内容。

/// 解析 JSON 并美化（2 空格缩进）。
pub(crate) fn format_json(input: &str) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(input).map_err(|err| format!("JSON 解析错误：{err}"))?;
    serde_json::to_string_pretty(&value).map_err(|err| format!("序列化失败：{err}"))
}

/// 解析 JSON 并压成一行。
pub(crate) fn compact_json(input: &str) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(input).map_err(|err| format!("JSON 解析错误：{err}"))?;
    serde_json::to_string(&value).map_err(|err| format!("序列化失败：{err}"))
}

/// 把非 ASCII 字符转成 `\uXXXX`（BMP 外的字符拆成 UTF-16 代理对），ASCII 原样保留。
pub(crate) fn to_unicode_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_ascii() {
            out.push(ch);
            continue;
        }
        let mut buf = [0u16; 2];
        for unit in ch.encode_utf16(&mut buf) {
            out.push_str(&format!("\\u{unit:04X}"));
        }
    }
    out
}

/// 把 `\uXXXX`（含代理对）还原成字符，其余内容原样保留。
pub(crate) fn from_unicode_escape(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        if let Some((ch, consumed)) = parse_u_escape(&chars, i) {
            out.push(ch);
            i += consumed;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// 添加转义：转成 JSON 字符串字面量的内容（不含首尾引号），中文保持原样。
pub(crate) fn add_escape(input: &str) -> String {
    let quoted = serde_json::to_string(input).unwrap_or_default();
    if quoted.len() >= 2 {
        quoted[1..quoted.len() - 1].to_string()
    } else {
        quoted
    }
}

/// 去除转义：还原 `\"` `\\` `\n` `\r` `\t` `\b` `\f` `\/` 与 `\uXXXX`。
pub(crate) fn remove_escape(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '\\' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        match chars.get(i + 1) {
            Some('n') => {
                out.push('\n');
                i += 2;
            }
            Some('r') => {
                out.push('\r');
                i += 2;
            }
            Some('t') => {
                out.push('\t');
                i += 2;
            }
            Some('b') => {
                out.push('\u{0008}');
                i += 2;
            }
            Some('f') => {
                out.push('\u{000C}');
                i += 2;
            }
            Some('"') => {
                out.push('"');
                i += 2;
            }
            Some('\'') => {
                out.push('\'');
                i += 2;
            }
            Some('/') => {
                out.push('/');
                i += 2;
            }
            Some('\\') => {
                out.push('\\');
                i += 2;
            }
            Some('u') | Some('U') => match parse_u_escape(&chars, i) {
                Some((ch, consumed)) => {
                    out.push(ch);
                    i += consumed;
                }
                None => {
                    out.push('\\');
                    i += 1;
                }
            },
            // 未知转义或末尾孤立反斜杠原样保留。
            _ => {
                out.push('\\');
                i += 1;
            }
        }
    }
    out
}

/// 字面量 `\` + `n` 换成真实换行；孤立反斜杠原样保留。
pub(crate) fn escaped_newline_to_raw(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && bytes.get(i + 1) == Some(&b'n') {
            out.push('\n');
            i += 2;
            continue;
        }
        let ch = input[i..].chars().next().unwrap_or('\u{FFFD}');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// 真实换行（含 `\r\n`、孤立 `\r`）换成字面量 `\` + `n`。
pub(crate) fn raw_newline_to_escaped(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str("\\n");
            }
            '\n' => out.push_str("\\n"),
            _ => out.push(ch),
        }
    }
    out
}

/// 解析 `\uXXXX`（或成对代理对），`i` 指向反斜杠。
fn parse_u_escape(chars: &[char], i: usize) -> Option<(char, usize)> {
    if chars.get(i) != Some(&'\\') {
        return None;
    }
    if !matches!(chars.get(i + 1), Some('u') | Some('U')) {
        return None;
    }
    let hi = hex4(chars, i + 2)?;

    if (0xD800..=0xDBFF).contains(&hi)
        && chars.get(i + 6) == Some(&'\\')
        && matches!(chars.get(i + 7), Some('u') | Some('U'))
        && let Some(lo) = hex4(chars, i + 8)
        && (0xDC00..=0xDFFF).contains(&lo)
    {
        let code = 0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00);
        if let Some(ch) = char::from_u32(code) {
            return Some((ch, 12));
        }
    }

    char::from_u32(hi).map(|ch| (ch, 6))
}

fn hex4(chars: &[char], start: usize) -> Option<u32> {
    if start + 4 > chars.len() {
        return None;
    }
    let mut value = 0u32;
    for k in 0..4 {
        value = value * 16 + chars[start + k].to_digit(16)?;
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_and_compact() {
        assert_eq!(format_json("{\"a\":1}").unwrap(), "{\n  \"a\": 1\n}");
        assert_eq!(compact_json("{\n  \"a\": 1\n}").unwrap(), "{\"a\":1}");
        assert!(format_json("{oops}").is_err());
        assert!(compact_json("\"未闭合").is_err());
    }

    #[test]
    fn unicode_escape_keeps_ascii() {
        assert_eq!(to_unicode_escape("a中b"), "a\\u4E2Db");
        assert_eq!(
            to_unicode_escape("{\"名字\":\"小马\"}"),
            "{\"\\u540D\\u5B57\":\"\\u5C0F\\u9A6C\"}"
        );
    }

    #[test]
    fn unicode_escape_roundtrip() {
        for s in ["中文", "{\"k\":\"值 value\"}", "emoji 😀 与 𠮷"] {
            assert_eq!(from_unicode_escape(&to_unicode_escape(s)), s);
        }
    }

    #[test]
    fn from_unicode_escape_handles_surrogate_pair() {
        assert_eq!(from_unicode_escape("\\uD83D\\uDE00"), "😀");
        assert_eq!(from_unicode_escape("\\u4E2D"), "中");
        assert_eq!(from_unicode_escape("\\u4e2d"), "中");
        assert_eq!(from_unicode_escape("\\uZZZZ"), "\\uZZZZ");
    }

    #[test]
    fn escape_roundtrip() {
        let raw = "a\"b\\c\nd\te";
        let escaped = add_escape(raw);
        assert_eq!(escaped, "a\\\"b\\\\c\\nd\\te");
        assert_eq!(remove_escape(&escaped), raw);
        assert_eq!(remove_escape("a\\/b"), "a/b");
    }

    #[test]
    fn newline_convert_roundtrip() {
        assert_eq!(escaped_newline_to_raw("a\\nb"), "a\nb");
        assert_eq!(escaped_newline_to_raw("中文\\n小马"), "中文\n小马");
        assert_eq!(escaped_newline_to_raw("a\\b"), "a\\b");
        assert_eq!(raw_newline_to_escaped("a\nb"), "a\\nb");
        assert_eq!(raw_newline_to_escaped("a\r\nb\rc"), "a\\nb\\nc");
        assert_eq!(
            raw_newline_to_escaped(&escaped_newline_to_raw("x\\ny")),
            "x\\ny"
        );
    }
}
