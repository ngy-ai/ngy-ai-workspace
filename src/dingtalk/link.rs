//! 生成在钉钉客户端中打开指定会话的 URI。
//!
//! 与钉钉客户端内部跳转保持一致：单聊用 `singleconversation?uid=<对方uid>`，
//! 群聊用 `conversation?cid=<群cid>`，由系统协议 `dingtalk://` 交给钉钉处理。

/// 生成打开群聊会话的链接（`cid` 为钉钉群会话 id）。
pub fn group_chat_url(cid: &str) -> String {
    format!(
        "dingtalk://dingtalkclient/page/conversation?cid={}",
        encode_component(cid)
    )
}

/// 生成打开单聊会话的链接（`peer_uid` 为对方钉钉 uid）。
pub fn single_chat_url(peer_uid: &str) -> String {
    format!(
        "dingtalk://dingtalkclient/page/singleconversation?uid={}",
        encode_component(peer_uid)
    )
}

/// 按 URI 组件规则做百分号编码（保留 RFC 3986 unreserved 字符）。
fn encode_component(value: &str) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_chat_url_uses_cid() {
        assert_eq!(
            group_chat_url("74992182367"),
            "dingtalk://dingtalkclient/page/conversation?cid=74992182367"
        );
    }

    #[test]
    fn single_chat_url_uses_peer_uid() {
        assert_eq!(
            single_chat_url("533589603"),
            "dingtalk://dingtalkclient/page/singleconversation?uid=533589603"
        );
    }

    #[test]
    fn encode_component_escapes_reserved_bytes() {
        assert_eq!(encode_component("a b&c=d"), "a%20b%26c%3Dd");
        assert_eq!(encode_component("A-z_0.~"), "A-z_0.~");
    }
}
