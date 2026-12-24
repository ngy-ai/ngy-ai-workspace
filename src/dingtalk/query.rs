//! 从解密后的钉钉本地库中读取工作台数据。
//!
//! 表结构（钉钉 Windows 客户端 V3）：
//! * `tbconversation`：会话；`type = 1` 单聊（cid 形如 `对方uid:我的uid`），`type = 2` 群聊；
//! * `tbmsg_000` ~ `tbmsg_127`：消息分表，按 `crc32(cid) % 128` 分片；
//! * `tblastmsg`：每个会话的最后一条消息；
//! * `tbuser_profile_v2`：用户昵称；`tbuser_group_nick`：群内昵称。
//!
//! `@我` / `@所有人` 没有现成索引（`at_me` 表在 V3 中为空），需要扫描 128 张消息分表的 `atIds` 列。

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use chrono::Local;
use rusqlite::{Connection, params};

use super::content;
use super::model::{ChatMessage, MentionGroup, MentionMessage, SingleChat, WorkbenchData};
use super::source;

/// `tbmsg_000` ~ `tbmsg_127` 共 128 张消息分表。
pub const SHARD_COUNT: usize = 128;
/// 单聊正文一次最多读取的最近消息数。
pub const CHAT_MESSAGE_LIMIT: usize = 120;

/// 读取整套工作台数据（定位数据目录 → 解密快照 → 查询）。耗时在秒级，应放在后台线程调用。
pub fn load_workbench_data() -> Result<WorkbenchData> {
    let profile = source::locate_profile()?;
    let uid = source::detect_uid(&profile.root)?;
    let snapshot_db = source::ensure_snapshot(&profile, &uid)?;

    let conn = Connection::open(&snapshot_db)
        .with_context(|| format!("打开本地快照库失败：{}", snapshot_db.display()))?;
    conn.busy_timeout(Duration::from_secs(5))
        .context("设置 SQLite busy_timeout 失败")?;

    let root_label = profile.root.display().to_string();
    query_workbench(&conn, &uid, &root_label, snapshot_db)
}

/// 读取某个单聊会话的最近消息（按时间正序返回，最多 `limit` 条）。
///
/// 可按 `cid` 精确命中消息分表：`crc32(cid) % 128`。
pub fn load_chat_messages(
    snapshot_db: &Path,
    cid: &str,
    me_uid: &str,
    my_name: &str,
    peer_name: &str,
    limit: usize,
) -> Result<Vec<ChatMessage>> {
    let conn = Connection::open(snapshot_db)
        .with_context(|| format!("打开本地快照库失败：{}", snapshot_db.display()))?;
    conn.busy_timeout(Duration::from_secs(5))
        .context("设置 SQLite busy_timeout 失败")?;

    let shard = shard_of(cid);
    let sql = format!(
        "SELECT mid, senderId, contentType, content, atIds, createdAt, recallStatus \
         FROM tbmsg_{shard:03} WHERE cid = ?1 ORDER BY createdAt DESC, mid DESC LIMIT ?2"
    );
    let mut stmt = conn
        .prepare(&sql)
        .with_context(|| format!("准备单聊消息查询失败（cid = {cid}）"))?;
    let rows = stmt
        .query_map(params![cid, limit as i64], |row| {
            Ok(RawMessage {
                mid: row.get::<_, Option<i64>>(0)?.unwrap_or(0),
                sender_id: row.get::<_, Option<i64>>(1)?.unwrap_or(0),
                content_type: row.get::<_, Option<i64>>(2)?.unwrap_or(1),
                content: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                at_ids: row.get::<_, Option<String>>(4)?,
                created_at: row.get::<_, Option<i64>>(5)?.unwrap_or(0),
                recall_status: row.get::<_, Option<i64>>(6)?.unwrap_or(0),
            })
        })
        .with_context(|| format!("查询单聊消息失败（cid = {cid}）"))?;

    let mut messages = Vec::new();
    for row in rows {
        let row = row.with_context(|| format!("解析单聊消息失败（cid = {cid}）"))?;
        if row.recall_status != 0 {
            continue;
        }
        let is_me = row.sender_id.to_string() == me_uid;
        messages.push(ChatMessage {
            mid: row.mid,
            sender_name: if is_me {
                "我".to_string()
            } else {
                peer_name.to_string()
            },
            is_me,
            created_at: row.created_at,
            text: content::summarize(
                &row.content,
                row.content_type,
                row.at_ids.as_deref(),
                me_uid,
                my_name,
            ),
        });
    }
    messages.reverse();
    Ok(messages)
}

/// 消息所属分表下标：`crc32(cid) % 128`（与钉钉客户端一致）。
pub fn shard_of(cid: &str) -> usize {
    (crc32fast::hash(cid.as_bytes()) as usize) % SHARD_COUNT
}

#[derive(Default)]
struct ConversationRow {
    conv_type: i64,
    title: String,
    origin_title: String,
    unread: i64,
    last_modify: i64,
}

struct LastMessageRow {
    sender_id: String,
    content_type: i64,
    content: String,
    at_ids: Option<String>,
    created_at: i64,
}

struct RawMessage {
    mid: i64,
    sender_id: i64,
    content_type: i64,
    content: String,
    at_ids: Option<String>,
    created_at: i64,
    recall_status: i64,
}

fn query_workbench(
    conn: &Connection,
    me_uid: &str,
    source_root: &str,
    snapshot_db: std::path::PathBuf,
) -> Result<WorkbenchData> {
    let profiles = load_profiles(conn)?;
    let group_nicks = load_group_nicks(conn)?;
    let conversations = load_conversations(conn)?;
    if conversations.is_empty() {
        bail!("钉钉本地库中没有任何会话（可能尚未登录或尚未同步消息）");
    }
    let last_messages = load_last_messages(conn)?;

    let my_name = profiles
        .get(me_uid)
        .cloned()
        .unwrap_or_else(|| "我".to_string());

    let mention_groups = load_mention_groups(
        conn,
        me_uid,
        &my_name,
        &profiles,
        &group_nicks,
        &conversations,
    )?;
    let single_chats =
        build_single_chats(&conversations, &last_messages, me_uid, &my_name, &profiles);

    Ok(WorkbenchData {
        my_uid: me_uid.to_string(),
        my_name,
        source_root: source_root.to_string(),
        snapshot_db,
        mention_groups,
        single_chats,
        loaded_at: Local::now(),
    })
}

fn load_profiles(conn: &Connection) -> Result<HashMap<String, String>> {
    let mut stmt = conn
        .prepare("SELECT uid, nick, realName, alias FROM tbuser_profile_v2")
        .context("准备用户资料查询失败（tbuser_profile_v2）")?;
    let rows = stmt
        .query_map([], |row| {
            let uid: i64 = row.get::<_, Option<i64>>(0)?.unwrap_or(0);
            let nick: Option<String> = row.get(1)?;
            let real_name: Option<String> = row.get(2)?;
            let alias: Option<String> = row.get(3)?;
            Ok((uid.to_string(), pick_name(nick, real_name, alias)))
        })
        .context("查询用户资料失败（tbuser_profile_v2）")?;
    let mut profiles = HashMap::new();
    for row in rows {
        let (uid, name) = row.context("解析用户资料行失败")?;
        if let Some(name) = name {
            profiles.insert(uid, name);
        }
    }
    Ok(profiles)
}

fn pick_name(
    nick: Option<String>,
    real_name: Option<String>,
    alias: Option<String>,
) -> Option<String> {
    [nick, real_name, alias]
        .into_iter()
        .flatten()
        .map(|name| name.trim().to_string())
        .find(|name| !name.is_empty())
}

fn load_group_nicks(conn: &Connection) -> Result<HashMap<(String, String), String>> {
    let mut stmt = conn
        .prepare("SELECT cid, uid, groupNick FROM tbuser_group_nick")
        .context("准备群内昵称查询失败（tbuser_group_nick）")?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            ))
        })
        .context("查询群内昵称失败（tbuser_group_nick）")?;
    let mut nicks = HashMap::new();
    for row in rows {
        let (cid, uid, nick) = row.context("解析群内昵称行失败")?;
        let nick = nick.trim().to_string();
        if !nick.is_empty() {
            nicks.insert((cid, uid), nick);
        }
    }
    Ok(nicks)
}

fn load_conversations(conn: &Connection) -> Result<HashMap<String, ConversationRow>> {
    let mut stmt = conn
        .prepare(
            "SELECT cid, type, title, originTitle, unreadCount, lastModify FROM tbconversation",
        )
        .context("准备会话查询失败（tbconversation）")?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                ConversationRow {
                    conv_type: row.get::<_, Option<i64>>(1)?.unwrap_or(0),
                    title: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    origin_title: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    unread: row.get::<_, Option<i64>>(4)?.unwrap_or(0),
                    last_modify: row.get::<_, Option<i64>>(5)?.unwrap_or(0),
                },
            ))
        })
        .context("查询会话失败（tbconversation）")?;
    let mut conversations = HashMap::new();
    for row in rows {
        let (cid, conv) = row.context("解析会话行失败")?;
        if !cid.is_empty() {
            conversations.insert(cid, conv);
        }
    }
    Ok(conversations)
}

fn load_last_messages(conn: &Connection) -> Result<HashMap<String, LastMessageRow>> {
    let mut stmt = conn
        .prepare("SELECT cid, senderId, contentType, content, atIds, createdAt FROM tblastmsg")
        .context("准备最后消息查询失败（tblastmsg）")?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                LastMessageRow {
                    sender_id: row
                        .get::<_, Option<i64>>(1)?
                        .map(|v| v.to_string())
                        .unwrap_or_default(),
                    content_type: row.get::<_, Option<i64>>(2)?.unwrap_or(1),
                    content: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    at_ids: row.get::<_, Option<String>>(4)?,
                    created_at: row.get::<_, Option<i64>>(5)?.unwrap_or(0),
                },
            ))
        })
        .context("查询最后消息失败（tblastmsg）")?;
    let mut last = HashMap::new();
    for row in rows {
        let (cid, message) = row.context("解析最后消息行失败")?;
        if !cid.is_empty() {
            last.insert(cid, message);
        }
    }
    Ok(last)
}

fn load_mention_groups(
    conn: &Connection,
    me_uid: &str,
    my_name: &str,
    profiles: &HashMap<String, String>,
    group_nicks: &HashMap<(String, String), String>,
    conversations: &HashMap<String, ConversationRow>,
) -> Result<Vec<MentionGroup>> {
    let me_pattern = format!("%\"{me_uid}\":%");
    let all_key_pattern = format!("%\"{}\":%", content::AT_ALL_UID);
    // 兼容不同版本的「所有人」值写法：`All`（SQLite LIKE 对 ASCII 大小写不敏感）或 `所有人`。
    let all_ascii_pattern = "%\"All\"%";
    let all_name_pattern = "%所有人%";
    let mut groups: HashMap<String, MentionGroup> = HashMap::new();

    for shard in 0..SHARD_COUNT {
        let sql = format!(
            "SELECT cid, mid, senderId, contentType, content, atIds, createdAt, recallStatus \
             FROM tbmsg_{shard:03} \
             WHERE atIds LIKE ?1 OR atIds LIKE ?2 OR atIds LIKE ?3 OR atIds LIKE ?4"
        );
        let mut stmt = conn
            .prepare(&sql)
            .with_context(|| format!("准备 @我 / @所有人 查询失败（tbmsg_{shard:03}）"))?;
        let rows = stmt
            .query_map(
                params![
                    &me_pattern,
                    &all_key_pattern,
                    all_ascii_pattern,
                    all_name_pattern
                ],
                |row| {
                    Ok((
                        row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                        RawMessage {
                            mid: row.get::<_, Option<i64>>(1)?.unwrap_or(0),
                            sender_id: row.get::<_, Option<i64>>(2)?.unwrap_or(0),
                            content_type: row.get::<_, Option<i64>>(3)?.unwrap_or(1),
                            content: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                            at_ids: row.get::<_, Option<String>>(5)?,
                            created_at: row.get::<_, Option<i64>>(6)?.unwrap_or(0),
                            recall_status: row.get::<_, Option<i64>>(7)?.unwrap_or(0),
                        },
                    ))
                },
            )
            .with_context(|| format!("查询 @我 / @所有人 失败（tbmsg_{shard:03}）"))?;

        for row in rows {
            let (cid, msg) =
                row.with_context(|| format!("解析 @我 / @所有人 消息失败（tbmsg_{shard:03}）"))?;
            if cid.is_empty() || msg.recall_status != 0 {
                continue;
            }
            let Some(at_ids) = msg.at_ids.as_deref() else {
                continue;
            };
            if !at_ids_mentions_me_or_all(at_ids, me_uid) {
                continue;
            }

            // 只保留群聊里的 @我 / @所有人；单聊/系统会话里的 atIds 不算「按群显示」。
            let conversation = conversations.get(&cid);
            if conversation.is_some_and(|conv| conv.conv_type != 2) {
                continue;
            }
            let title = group_title(&cid, conversation);

            let sender_id = msg.sender_id.to_string();
            let sender_name = group_nicks
                .get(&(cid.clone(), sender_id.clone()))
                .or_else(|| profiles.get(&sender_id))
                .cloned()
                .unwrap_or_else(|| "群成员".to_string());

            let text = content::summarize(
                &msg.content,
                msg.content_type,
                Some(at_ids),
                me_uid,
                my_name,
            );

            let group = groups.entry(cid.clone()).or_insert_with(|| MentionGroup {
                cid,
                title,
                preview: String::new(),
                latest_at: 0,
                mentions: Vec::new(),
            });
            group.mentions.push(MentionMessage {
                mid: msg.mid,
                sender_name,
                created_at: msg.created_at,
                text,
            });
        }
    }

    let mut list: Vec<MentionGroup> = groups.into_values().collect();
    for group in &mut list {
        group.mentions.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.mid.cmp(&a.mid))
        });
        if let Some(latest) = group.mentions.first() {
            group.latest_at = latest.created_at;
            group.preview = format!(
                "{}: {}",
                latest.sender_name,
                content::single_line_preview(&latest.text, 60)
            );
        }
    }
    list.sort_by(|a, b| {
        b.latest_at
            .cmp(&a.latest_at)
            .then_with(|| a.title.cmp(&b.title))
    });
    Ok(list)
}

fn build_single_chats(
    conversations: &HashMap<String, ConversationRow>,
    last_messages: &HashMap<String, LastMessageRow>,
    me_uid: &str,
    my_name: &str,
    profiles: &HashMap<String, String>,
) -> Vec<SingleChat> {
    let mut chats = Vec::new();
    for (cid, conv) in conversations {
        if conv.conv_type != 1 {
            continue;
        }
        let peer_uid = cid
            .split(':')
            .find(|part| !part.is_empty() && *part != me_uid)
            .unwrap_or("")
            .to_string();
        let peer_name = profiles.get(&peer_uid).cloned().unwrap_or_else(|| {
            if peer_uid.is_empty() {
                cid.clone()
            } else {
                format!("用户 {peer_uid}")
            }
        });

        let (preview, last_activity) = match last_messages.get(cid) {
            Some(last) => {
                let text = content::summarize(
                    &last.content,
                    last.content_type,
                    last.at_ids.as_deref(),
                    me_uid,
                    my_name,
                );
                let flat = content::single_line_preview(&text, 80);
                let preview = if last.sender_id == me_uid {
                    format!("我: {flat}")
                } else {
                    flat
                };
                (preview, last.created_at.max(0))
            }
            None => ("暂无消息".to_string(), conv.last_modify),
        };

        chats.push(SingleChat {
            cid: cid.clone(),
            peer_uid,
            peer_name,
            unread: conv.unread.max(0) as u32,
            last_activity,
            preview,
        });
    }
    chats.sort_by(|a, b| {
        b.last_activity
            .cmp(&a.last_activity)
            .then_with(|| a.peer_name.cmp(&b.peer_name))
    });
    chats
}

fn group_title(cid: &str, conversation: Option<&ConversationRow>) -> String {
    if let Some(conv) = conversation {
        let title = conv.title.trim();
        if !title.is_empty() {
            return title.to_string();
        }
        let origin = conv.origin_title.trim();
        if !origin.is_empty() {
            return origin.to_string();
        }
    }
    format!("群聊 {cid}")
}

/// 精确判断 `atIds`（JSON 对象，键为被 @ 人的 uid）里是否包含当前账号或 `@所有人`。
fn at_ids_mentions_me_or_all(at_ids: &str, me_uid: &str) -> bool {
    let trimmed = at_ids.trim();
    if trimmed.starts_with('{') {
        if let Ok(map) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(trimmed)
        {
            return map.contains_key(me_uid)
                || map.iter().any(|(uid, name)| {
                    uid == content::AT_ALL_UID || name.as_str().is_some_and(content::is_at_all_name)
                });
        }
    }
    // 解析失败时退回到带引号的键/值匹配，避免把 `123` 误配到 `1234`。
    trimmed.contains(&format!("\"{me_uid}\":"))
        || trimmed.contains(&format!("\"{}\":", content::AT_ALL_UID))
        || trimmed.contains("\"所有人\"")
        || trimmed.to_ascii_lowercase().contains("\"all\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shard_matches_dingtalk_crc32_layout() {
        // 来自真实数据的对应关系（cid → tbmsg 分表下标）
        assert_eq!(shard_of("21000:245416324"), 120);
        assert_eq!(shard_of("87700622:245416324"), 72);
        assert_eq!(shard_of("74992182367"), 67);
        assert_eq!(shard_of("165511:245416324"), 124);
        assert_eq!(shard_of("20981:245416324"), 88);
    }

    #[test]
    fn at_ids_match_me_or_all() {
        assert!(at_ids_mentions_me_or_all(
            r#"{"245416324":"宁贯一"}"#,
            "245416324"
        ));
        assert!(!at_ids_mentions_me_or_all(
            r#"{"2454163240":"别人"}"#,
            "245416324"
        ));
        assert!(!at_ids_mentions_me_or_all(
            r#"{"137057909":"章红兵"}"#,
            "245416324"
        ));
        assert!(at_ids_mentions_me_or_all(r#"{"10":"所有人"}"#, "245416324"));
        assert!(at_ids_mentions_me_or_all(r#"{"10":"All"}"#, "245416324"));
        assert!(at_ids_mentions_me_or_all(
            r#"{"10":"所有人","533589603":"杨帅"}"#,
            "245416324"
        ));
        assert!(at_ids_mentions_me_or_all(
            r#"{"533589603":"所有人"}"#,
            "245416324"
        ));
        assert!(!at_ids_mentions_me_or_all("", "245416324"));
    }

    #[test]
    fn load_mention_groups_includes_at_all_in_group_chats() {
        let conn = Connection::open_in_memory().unwrap();
        for shard in 0..SHARD_COUNT {
            conn.execute_batch(&format!(
                "CREATE TABLE tbmsg_{shard:03} (
                    cid TEXT, mid INTEGER, senderId INTEGER, contentType INTEGER,
                    content TEXT, atIds TEXT, createdAt INTEGER, recallStatus INTEGER
                );"
            ))
            .unwrap();
        }

        let insert = |cid: &str,
                      mid: i64,
                      sender_id: i64,
                      content_type: i64,
                      content: &str,
                      at_ids: &str,
                      created_at: i64,
                      recall: i64| {
            let shard = shard_of(cid);
            conn.execute(
                &format!(
                    "INSERT INTO tbmsg_{shard:03} \
                     (cid, mid, senderId, contentType, content, atIds, createdAt, recallStatus) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
                ),
                params![
                    cid,
                    mid,
                    sender_id,
                    content_type,
                    content,
                    at_ids,
                    created_at,
                    recall
                ],
            )
            .unwrap();
        };

        let group_cid = "8113697428";
        let single_cid = "165511:245416324";
        insert(
            group_cid,
            1,
            100,
            1,
            r#"{"text":"@245416324 看下工单"}"#,
            r#"{"245416324":"宁贯一"}"#,
            1000,
            0,
        );
        insert(
            group_cid,
            2,
            100,
            1,
            r#"{"text":"@10 大家周报"}"#,
            r#"{"10":"All"}"#,
            2000,
            0,
        );
        insert(
            group_cid,
            3,
            100,
            1,
            r#"{"text":"@10 通知"}"#,
            r#"{"10":"所有人"}"#,
            3000,
            0,
        );
        insert(
            group_cid,
            4,
            100,
            1,
            r#"{"text":"@10 已撤回"}"#,
            r#"{"10":"所有人"}"#,
            4000,
            1,
        );
        insert(
            group_cid,
            5,
            100,
            1,
            r#"{"text":"@137057909 别人"}"#,
            r#"{"137057909":"章红兵"}"#,
            5000,
            0,
        );
        insert(
            single_cid,
            6,
            100,
            1,
            r#"{"text":"@10 单聊"}"#,
            r#"{"10":"所有人"}"#,
            6000,
            0,
        );

        let mut conversations = HashMap::new();
        conversations.insert(
            group_cid.to_string(),
            ConversationRow {
                conv_type: 2,
                title: "监控群".to_string(),
                origin_title: String::new(),
                unread: 0,
                last_modify: 0,
            },
        );
        conversations.insert(
            single_cid.to_string(),
            ConversationRow {
                conv_type: 1,
                title: String::new(),
                origin_title: String::new(),
                unread: 0,
                last_modify: 0,
            },
        );

        let mut profiles = HashMap::new();
        profiles.insert("245416324".to_string(), "宁贯一".to_string());
        profiles.insert("100".to_string(), "告警机器人".to_string());

        let groups = load_mention_groups(
            &conn,
            "245416324",
            "宁贯一",
            &profiles,
            &HashMap::new(),
            &conversations,
        )
        .unwrap();

        assert_eq!(groups.len(), 1);
        let group = &groups[0];
        assert_eq!(group.title, "监控群");
        assert_eq!(group.count(), 3);
        assert_eq!(group.latest_at, 3000);
        assert_eq!(group.preview, "告警机器人: @所有人 通知");
        assert_eq!(group.mentions[0].mid, 3);
        assert_eq!(group.mentions[0].text, "@所有人 通知");
        assert_eq!(group.mentions[1].mid, 2);
        assert_eq!(group.mentions[1].text, "@所有人 大家周报");
        assert_eq!(group.mentions[2].mid, 1);
        assert_eq!(group.mentions[2].text, "@我 看下工单");
    }

    #[test]
    fn peer_uid_is_other_side_of_cid() {
        let me = "245416324";
        assert_eq!(
            "165511:245416324"
                .split(':')
                .find(|part| *part != me)
                .unwrap(),
            "165511"
        );
        assert_eq!(
            "245416324:2416637362"
                .split(':')
                .find(|part| *part != me)
                .unwrap(),
            "2416637362"
        );
    }
}
