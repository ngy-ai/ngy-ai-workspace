//! 工作台使用的数据结构（全部为可跨线程传递的纯数据）。

use std::path::PathBuf;

use chrono::{DateTime, Local};

/// 一次读取得到的完整工作台数据。
#[derive(Clone, Debug)]
pub struct WorkbenchData {
    /// 当前登录账号的钉钉 uid（纯数字）。
    pub my_uid: String,
    /// 当前登录账号的显示名。
    pub my_name: String,
    /// 钉钉本机数据根目录（例如 `D:\DingTalkAppData\DingTalk`）。
    pub source_root: String,
    /// 解密后的本地快照库路径（供按需读取单聊正文）。
    pub snapshot_db: PathBuf,
    /// `@我 / @所有人` 的消息，按群分组；按最新一次被 @ 的时间倒序。
    pub mention_groups: Vec<MentionGroup>,
    /// 单聊会话，按最近活跃时间倒序，一人一行。
    pub single_chats: Vec<SingleChat>,
    /// 读取完成的本地时间。
    pub loaded_at: DateTime<Local>,
}

impl WorkbenchData {
    /// `@我 / @所有人` 消息总数。
    pub fn total_mentions(&self) -> usize {
        self.mention_groups.iter().map(|g| g.mentions.len()).sum()
    }

    /// 统计 `now` 所在本地自然日有消息的对象数（`@` 群数 + 单聊人数）。
    ///
    /// 口径与左侧列表的「当日」筛选一致：群的 `latest_at`、单聊的
    /// `last_activity` 落在当天即计入。
    pub fn daily_counts(&self, now: &DateTime<Local>) -> DailyObjectCounts {
        let today = now.date_naive();
        let is_today = |ms: i64| {
            ms > 0
                && DateTime::from_timestamp_millis(ms)
                    .is_some_and(|dt| dt.with_timezone(&Local).date_naive() == today)
        };
        DailyObjectCounts {
            mention_groups: self
                .mention_groups
                .iter()
                .filter(|group| is_today(group.latest_at))
                .count(),
            single_chats: self
                .single_chats
                .iter()
                .filter(|chat| is_today(chat.last_activity))
                .count(),
        }
    }
}

/// 当日有消息的对象数：`@` 群数 + 单聊人数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DailyObjectCounts {
    /// 当日有 `@我 / @所有人` 消息的群数。
    pub mention_groups: usize,
    /// 当日有消息的单聊人数。
    pub single_chats: usize,
}

impl DailyObjectCounts {
    /// 当日有消息的对象总数。
    pub fn total(&self) -> usize {
        self.mention_groups + self.single_chats
    }

    /// 任务栏角标文字：没有对象时返回 `None`（清空角标），超过 99 显示 `99+`。
    pub fn badge_label(&self) -> Option<String> {
        match self.total() {
            0 => None,
            total if total > 99 => Some("99+".to_string()),
            total => Some(total.to_string()),
        }
    }

    /// 悬停提示与底部状态栏共用的分项文案。
    pub fn summary(&self) -> String {
        format!(
            "今日：@ 群 {} · 单聊 {} 人",
            self.mention_groups, self.single_chats
        )
    }
}

/// 一个群里 `@我 / @所有人` 的消息集合。
#[derive(Clone, Debug)]
pub struct MentionGroup {
    pub cid: String,
    pub title: String,
    /// 列表用单行预览：`最近一位发送者: 摘要`。
    pub preview: String,
    /// 最新一条 `@我 / @所有人` 的时间（毫秒时间戳）。
    pub latest_at: i64,
    /// 该群里 `@我 / @所有人` 的消息，最新在前。
    pub mentions: Vec<MentionMessage>,
}

impl MentionGroup {
    pub fn count(&self) -> usize {
        self.mentions.len()
    }
}

/// 一条 `@我 / @所有人` 的消息。
#[derive(Clone, Debug)]
pub struct MentionMessage {
    pub mid: i64,
    pub sender_name: String,
    pub created_at: i64,
    pub text: String,
}

/// 一个单聊联系人。
#[derive(Clone, Debug)]
pub struct SingleChat {
    pub cid: String,
    pub peer_uid: String,
    pub peer_name: String,
    pub unread: u32,
    /// 最近活跃时间（最后一条消息时间，缺失时回退会话修改时间）。
    pub last_activity: i64,
    /// 列表用单行预览，自己发的会带 `我: ` 前缀。
    pub preview: String,
}

/// 单聊正文中的一条消息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMessage {
    pub mid: i64,
    pub sender_name: String,
    pub is_me: bool,
    pub created_at: i64,
    pub text: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn local(y: i32, m: u32, d: u32, h: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(y, m, d, h, 0, 0).unwrap()
    }

    fn data_with(groups: &[i64], chats: &[i64]) -> WorkbenchData {
        WorkbenchData {
            my_uid: "1".into(),
            my_name: "测试".into(),
            source_root: String::new(),
            snapshot_db: PathBuf::new(),
            mention_groups: groups
                .iter()
                .enumerate()
                .map(|(i, &latest_at)| MentionGroup {
                    cid: format!("group-{i}"),
                    title: format!("群 {i}"),
                    preview: String::new(),
                    latest_at,
                    mentions: Vec::new(),
                })
                .collect(),
            single_chats: chats
                .iter()
                .enumerate()
                .map(|(i, &last_activity)| SingleChat {
                    cid: format!("chat-{i}"),
                    peer_uid: format!("uid-{i}"),
                    peer_name: format!("联系人 {i}"),
                    unread: 0,
                    last_activity,
                    preview: String::new(),
                })
                .collect(),
            loaded_at: local(2026, 12, 22, 9),
        }
    }

    #[test]
    fn daily_counts_only_includes_objects_from_today() {
        let now = local(2026, 12, 22, 18);
        let today = local(2026, 12, 22, 8).timestamp_millis();
        let yesterday = local(2026, 12, 21, 23).timestamp_millis();
        let data = data_with(&[today, yesterday, 0], &[today, today, yesterday]);

        let counts = data.daily_counts(&now);
        assert_eq!(counts.mention_groups, 1);
        assert_eq!(counts.single_chats, 2);
        assert_eq!(counts.total(), 3);
    }

    #[test]
    fn badge_label_clears_zero_and_caps_at_99_plus() {
        let counts = |mention_groups, single_chats| DailyObjectCounts {
            mention_groups,
            single_chats,
        };
        assert_eq!(counts(0, 0).badge_label(), None);
        assert_eq!(counts(1, 0).badge_label().as_deref(), Some("1"));
        assert_eq!(counts(60, 39).badge_label().as_deref(), Some("99"));
        assert_eq!(counts(60, 40).badge_label().as_deref(), Some("99+"));
        assert_eq!(counts(80, 80).badge_label().as_deref(), Some("99+"));
    }

    #[test]
    fn summary_lists_mention_groups_and_single_chats() {
        let counts = DailyObjectCounts {
            mention_groups: 6,
            single_chats: 2,
        };
        assert_eq!(counts.summary(), "今日：@ 群 6 · 单聊 2 人");
    }
}
