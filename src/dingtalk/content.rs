//! 钉钉消息 `content` 字段（JSON）到可读文本的归纳。
//!
//! 钉钉本地库中每条消息的正文是一个 JSON 串，按 `contentType` 区分：
//! 文本、富文本 markdown、动态卡片、文件、表单、群公告…… 这里不追求还原
//! 原始排版，只把正文提炼成一段适合在工作台里阅读与检索的纯文本。

use std::collections::HashMap;

use serde_json::Value;

/// 单条消息提炼后的文本上限（字符数），避免超大卡片/转发把内存和界面拖垮。
const MAX_TEXT_CHARS: usize = 1200;
/// 钉钉 `atIds` 中代表「所有人」的保留 uid。
pub(super) const AT_ALL_UID: &str = "10";
/// `@所有人` 的统一展示文案。
const AT_ALL_LABEL: &str = "@所有人";

/// 判断 `atIds` 里某个条目是否表示「所有人」。
pub(super) fn is_at_all_name(name: &str) -> bool {
    let name = name.trim();
    name.eq_ignore_ascii_case("all") || name == "所有人"
}

/// 把消息正文转成纯文本。
///
/// * `at_ids`：消息的 `atIds` 列（形如 `{"245416324":"宁贯一"}`），用于把 `@<uid>` 还原成人名；
/// * 提到当前账号时统一显示为 `@我`，提到所有人时统一显示为 `@所有人`。
pub fn summarize(
    raw: &str,
    content_type: i64,
    at_ids: Option<&str>,
    me_uid: &str,
    my_name: &str,
) -> String {
    let value: Value = serde_json::from_str(raw).unwrap_or(Value::Null);

    let mut text = extract_text(&value, content_type).unwrap_or_default();
    if text.trim().is_empty() {
        text = fallback_text(content_type);
    }

    if text.contains('@') {
        let at_map = parse_at_map(at_ids);
        let mentions_me = at_map.contains_key(me_uid);
        text = replace_at_tokens(&text, &at_map, me_uid);
        if mentions_me && !my_name.is_empty() && my_name != "我" {
            // 富文本/卡片里的 @ 是直接写名字的（`@宁贯一`），与纯文本的 `@<uid>` 保持一致。
            text = text.replace(&format!("@{my_name}"), "@我");
        }
    }

    truncate_chars(text.trim(), MAX_TEXT_CHARS)
}

/// 压成单行并截断，用于列表预览。
pub fn single_line_preview(text: &str, max_chars: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_chars(&flat, max_chars)
}

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn parse_at_map(at_ids: Option<&str>) -> HashMap<String, String> {
    let Some(raw) = at_ids.map(str::trim).filter(|s| s.starts_with('{')) else {
        return HashMap::new();
    };
    serde_json::from_str::<HashMap<String, Value>>(raw)
        .map(|map| {
            map.into_iter()
                .filter_map(|(uid, name)| name.as_str().map(|n| (uid, n.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

fn extract_text(value: &Value, content_type: i64) -> Option<String> {
    if let Some(text) = value.get("text").and_then(Value::as_str) {
        if !text.trim().is_empty() {
            return Some(text.to_string());
        }
    }

    // 正文可能在顶层，也可能在 attachments[0].extension（一个 JSON 字符串）里。
    if let Some(text) = extract_from_object(value, content_type) {
        if !text.trim().is_empty() {
            return Some(text);
        }
    }

    if let Some(attachments) = value.get("attachments").and_then(Value::as_array) {
        for attachment in attachments {
            if let Some(extension) = attachment.get("extension") {
                match extension {
                    Value::String(raw) => {
                        if let Ok(parsed) = serde_json::from_str::<Value>(raw) {
                            if let Some(text) = extract_from_object(&parsed, content_type) {
                                if !text.trim().is_empty() {
                                    return Some(text);
                                }
                            }
                        }
                    }
                    Value::Object(_) => {
                        if let Some(text) = extract_from_object(extension, content_type) {
                            if !text.trim().is_empty() {
                                return Some(text);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    None
}

fn extract_from_object(obj: &Value, content_type: i64) -> Option<String> {
    let str_field = |key: &str| obj.get(key).and_then(Value::as_str).map(str::trim);

    // 语音文件：优先展示转写文字。
    if content_type == 501 {
        if let Some(name) = str_field("f_name") {
            if is_audio_file(name) {
                return Some(match str_field("text") {
                    Some(text) if !text.is_empty() => format!("[语音] {text}"),
                    _ => "[语音]".to_string(),
                });
            }
        }
    }

    if let Some(markdown) = str_field("markdown") {
        if !markdown.is_empty() {
            return Some(strip_markdown(markdown));
        }
    }
    if let Some(ding) = str_field("dingContent") {
        if !ding.is_empty() {
            return Some(ding.to_string());
        }
    }
    if let Some(card) = str_field("interactiveCardLastMessage") {
        if !card.is_empty() {
            return Some(card.to_string());
        }
    }
    if let Some(i18n) = str_field("LastMessageI18n") {
        if let Some(text) = pick_i18n_text(i18n) {
            return Some(text);
        }
    }
    if let Some(form) = str_field("b_form") {
        return Some(form_summary(form));
    }
    if let Some(desc) = str_field("desc") {
        if !desc.is_empty() {
            return Some(desc.to_string());
        }
    }
    if let Some(text) = str_field("text") {
        if !text.is_empty() {
            return Some(text.to_string());
        }
    }
    if let Some(name) = str_field("f_name") {
        if !name.is_empty() {
            return Some(format_file(name, content_type));
        }
    }
    if let Some(title) = str_field("title") {
        if !title.is_empty() {
            return Some(title.to_string());
        }
    }
    if let Some(content) = str_field("content") {
        if !content.is_empty() {
            return Some(content.to_string());
        }
    }
    None
}

fn format_file(name: &str, content_type: i64) -> String {
    match content_type {
        503 => format!("[文件夹] {name}"),
        501 if is_audio_file(name) => format!("[语音] {name}"),
        _ => format!("[文件] {name}"),
    }
}

fn is_audio_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    const AUDIO_EXTS: [&str; 9] = [
        ".amr", ".slk", ".pcm", ".mp3", ".wav", ".m4a", ".aac", ".ogg", ".silk",
    ];
    AUDIO_EXTS.iter().any(|ext| lower.ends_with(ext))
}

/// `LastMessageI18n` 形如 `{"zh_CN":"...","en_US":"..."}`，优先取中文。
fn pick_i18n_text(raw: &str) -> Option<String> {
    let value: Value = serde_json::from_str(raw).ok()?;
    let object = value.as_object()?;
    for locale in ["zh_CN", "zh", "en_US", "en"] {
        if let Some(text) = object.get(locale).and_then(Value::as_str) {
            if !text.trim().is_empty() {
                return Some(text.to_string());
            }
        }
    }
    object
        .values()
        .filter_map(Value::as_str)
        .find(|text| !text.trim().is_empty())
        .map(str::to_string)
}

/// 审批表单 `b_form` 是 `[{"k":"审批标题","v":"报销申请"}, ...]` 形式的 JSON 数组。
fn form_summary(raw: &str) -> String {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw) else {
        return "[表单]".to_string();
    };
    let mut parts: Vec<String> = Vec::new();
    for item in &items {
        let key = item.get("k").and_then(Value::as_str).unwrap_or("").trim();
        let value = item.get("v").and_then(Value::as_str).unwrap_or("").trim();
        if value.is_empty() {
            continue;
        }
        if key.is_empty() {
            parts.push(value.to_string());
        } else {
            parts.push(format!("{key}：{value}"));
        }
    }
    if parts.is_empty() {
        "[表单]".to_string()
    } else {
        format!("[表单] {}", parts.join("；"))
    }
}

fn fallback_text(content_type: i64) -> String {
    match content_type {
        1 => "（空消息）".to_string(),
        2 => "[图片]".to_string(),
        3 => "[语音]".to_string(),
        102 => "[告警消息]".to_string(),
        202 => "[视频]".to_string(),
        300 => "[表单]".to_string(),
        500 => "[文件]".to_string(),
        501 => "[语音]".to_string(),
        503 => "[文件夹]".to_string(),
        1101 => "[语音通话]".to_string(),
        1200 | 1201 => "[图文消息]".to_string(),
        1400 => "[审批]".to_string(),
        1500 => "[合并转发]".to_string(),
        1600 => "[钉消息]".to_string(),
        2900 => "[群公告]".to_string(),
        2950 => "[互动卡片]".to_string(),
        3100 => "[动态卡片]".to_string(),
        other => format!("[消息类型 {other}]"),
    }
}

/// 把 `@<数字uid>` 替换成 `@我`、`@所有人` 或 atIds 里登记的名字；无法识别的 token 原样保留。
fn replace_at_tokens(text: &str, at_map: &HashMap<String, String>, me_uid: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'@' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            let digits = &text[start..end];
            if digits == AT_ALL_UID && at_map.contains_key(digits) {
                out.push_str(AT_ALL_LABEL);
                i = end;
                continue;
            }
            if digits.len() >= 5 {
                if digits == me_uid {
                    out.push_str("@我");
                    i = end;
                    continue;
                }
                if let Some(name) = at_map.get(digits) {
                    if is_at_all_name(name) {
                        out.push_str(AT_ALL_LABEL);
                    } else {
                        out.push('@');
                        out.push_str(name);
                    }
                    i = end;
                    continue;
                }
            }
        }
        let ch = text[i..].chars().next().expect("valid utf-8 boundary");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// 精简 markdown：去掉引用/标题/列表符号、HTML 标签、链接地址与强调符号，保留可读文字。
pub fn strip_markdown(markdown: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for raw_line in markdown.lines() {
        let mut line = raw_line.trim().to_string();
        if line.is_empty() {
            continue;
        }
        if is_horizontal_rule(&line) {
            continue;
        }
        loop {
            let before = line.clone();
            let trimmed = line.trim_start();
            if let Some(rest) = trimmed.strip_prefix('>') {
                line = rest.trim_start().to_string();
            } else if trimmed.starts_with('#') {
                let rest = trimmed.trim_start_matches('#');
                if rest.starts_with(' ') {
                    line = rest.trim_start().to_string();
                }
            } else if let Some(rest) = trimmed
                .strip_prefix("- ")
                .or_else(|| trimmed.strip_prefix("* "))
                .or_else(|| trimmed.strip_prefix("• "))
            {
                line = rest.to_string();
            } else if let Some(rest) = strip_ordered_marker(trimmed) {
                line = rest.to_string();
            }
            if line == before {
                break;
            }
        }
        let cleaned = clean_inline(&line);
        if !cleaned.is_empty() {
            lines.push(cleaned);
        }
    }
    lines.join("\n")
}

fn is_horizontal_rule(line: &str) -> bool {
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    compact.len() >= 3
        && (compact.chars().all(|c| c == '-')
            || compact.chars().all(|c| c == '*')
            || compact.chars().all(|c| c == '_'))
}

fn strip_ordered_marker(line: &str) -> Option<&str> {
    let digits_end = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits_end == 0 {
        return None;
    }
    let rest = &line[digits_end..];
    let rest = rest.strip_prefix('.').or_else(|| rest.strip_prefix(')'))?;
    rest.strip_prefix(' ')
}

fn clean_inline(line: &str) -> String {
    let mut text = replace_images_with_placeholder(line);
    text = unwrap_links(&text);
    text = strip_html_tags(&text);
    for marker in ["**", "__", "`", "~~"] {
        text = text.replace(marker, "");
    }
    // 压缩连续空白
    let mut out = String::with_capacity(text.len());
    let mut prev_space = false;
    for ch in text.chars() {
        if ch == ' ' || ch == '\t' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn replace_images_with_placeholder(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("![") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(close) = after.find("](") {
            let tail = &after[close + 2..];
            if let Some(end) = tail.find(')') {
                out.push_str("[图片]");
                rest = &tail[end + 1..];
                continue;
            }
        }
        out.push_str("![");
        rest = after;
    }
    out.push_str(rest);
    out
}

/// `[文字](地址)` → `文字`。
fn unwrap_links(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        if let Some(mid) = after.find("](") {
            let label = &after[..mid];
            let tail = &after[mid + 2..];
            // 地址里可能带括号，按配对找到链接终点
            let mut depth = 1usize;
            let mut end = None;
            for (idx, ch) in tail.char_indices() {
                match ch {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(idx);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(end) = end {
                out.push_str(label);
                rest = &tail[end + 1..];
                continue;
            }
        }
        out.push('[');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('>') {
            Some(end) if !after[..end].contains('<') => {
                rest = &after[end + 1..];
            }
            _ => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: &str = "245416324";

    #[test]
    fn plain_text_mention_is_rewritten() {
        let raw = r#"{"contentType":1,"text":"@245416324 贯一，看下工单 @393981927 也看下"}"#;
        let at_ids = r#"{"245416324":"宁贯一","393981927":"刘为为"}"#;
        let text = summarize(raw, 1, Some(at_ids), ME, "宁贯一");
        assert_eq!(text, "@我 贯一，看下工单 @刘为为 也看下");
    }

    #[test]
    fn at_all_mention_is_rewritten() {
        let raw = r#"{"contentType":1,"text":"@10 大家周报还是要按时写 @245416324 也看下"}"#;
        let at_ids = r#"{"10":"All","245416324":"宁贯一"}"#;
        let text = summarize(raw, 1, Some(at_ids), ME, "宁贯一");
        assert_eq!(text, "@所有人 大家周报还是要按时写 @我 也看下");

        let raw = r#"{"contentType":1,"text":"@10 通知"}"#;
        let text = summarize(raw, 1, Some(r#"{"10":"所有人"}"#), ME, "宁贯一");
        assert_eq!(text, "@所有人 通知");
    }

    #[test]
    fn rich_text_at_all_is_kept() {
        let extension = serde_json::json!({
            "markdown": "提醒：@所有人\n@10 请查看"
        })
        .to_string();
        let raw = serde_json::json!({
            "contentType": 1200,
            "attachments": [{"extension": extension}]
        })
        .to_string();
        let text = summarize(&raw, 1200, Some(r#"{"10":"所有人"}"#), ME, "宁贯一");
        assert!(text.contains("提醒：@所有人"), "{text}");
        assert!(text.contains("@所有人 请查看"), "{text}");
    }

    #[test]
    fn rich_text_markdown_keeps_quotes_and_links() {
        let extension = serde_json::json!({
            "markdown": "> ###### 宁贯一\n> @章红兵 @童红伟 装上 filebeat\n\n---------------\n#### @宁贯一 @章红兵 http://10.0.0.1:8000/goto/abc\n![截图](http://img/x.png)"
        })
        .to_string();
        let raw = serde_json::json!({
            "contentType": 1200,
            "attachments": [{"extension": extension}]
        })
        .to_string();
        let at_ids = r#"{"245416324":"宁贯一","137057909":"章红兵"}"#;
        let text = summarize(&raw, 1200, Some(at_ids), ME, "宁贯一");
        assert!(text.contains("@章红兵 @童红伟 装上 filebeat"), "{text}");
        assert!(
            text.contains("@我 @章红兵 http://10.0.0.1:8000/goto/abc"),
            "{text}"
        );
        assert!(text.contains("[图片]"), "{text}");
        assert!(!text.contains('#'), "{text}");
    }

    #[test]
    fn dynamic_card_uses_desc() {
        let raw = r#"{"atMsgStatus":"[]","attachments":[{"extension":"{\"desc\":\"@宁贯一 [图片]重启了\",\"miniAppId\":\"1\"}"}]}"#;
        let at_ids = r#"{"245416324":"宁贯一"}"#;
        assert_eq!(
            summarize(raw, 3100, Some(at_ids), ME, "宁贯一"),
            "@我 [图片]重启了"
        );
    }

    #[test]
    fn group_notice_uses_i18n() {
        let raw = r#"{"attachments":[{"extension":"{\"LastMessageI18n\":\"{\\\"en_US\\\":\\\"a notice\\\",\\\"zh_CN\\\":\\\"【群公告】放假通知\\\"}\"}"}]}"#;
        assert_eq!(summarize(raw, 2900, None, ME, ""), "【群公告】放假通知");
    }

    #[test]
    fn file_and_voice_placeholders() {
        let file = r#"{"attachments":[{"extension":"{\"f_name\":\"sheet.xlsx\"}"}]}"#;
        assert_eq!(summarize(file, 500, None, ME, ""), "[文件] sheet.xlsx");

        let voice =
            r#"{"attachments":[{"extension":"{\"f_name\":\"voice.pcm\",\"text\":\"我达到了\"}"}]}"#;
        assert_eq!(summarize(voice, 501, None, ME, ""), "[语音] 我达到了");

        let extension = serde_json::json!({
            "b_form": serde_json::json!([{"k": "审批标题", "v": "报销"}]).to_string()
        })
        .to_string();
        let form = serde_json::json!({
            "attachments": [{"extension": extension}]
        })
        .to_string();
        assert_eq!(summarize(&form, 300, None, ME, ""), "[表单] 审批标题：报销");
    }

    #[test]
    fn image_and_unknown_types_fall_back() {
        assert_eq!(summarize(r#"{"contentType":2}"#, 2, None, ME, ""), "[图片]");
        assert_eq!(summarize("{}", 9999, None, ME, ""), "[消息类型 9999]");
    }

    #[test]
    fn preview_is_single_line_and_truncated() {
        let preview = single_line_preview("第一行\n第二行   还有空格", 8);
        assert!(!preview.contains('\n'));
        assert_eq!(preview.chars().count(), 8);
        assert!(preview.ends_with('…'));
    }
}
