//! 本机钉钉数据读取：定位已登录账号 → 解密 V3 本地库快照 → 查询 `@我 / @所有人` 与单聊。

pub mod content;
pub mod crypto;
pub mod link;
pub mod model;
pub mod query;
pub mod source;

pub use link::{group_chat_url, single_chat_url};

pub use model::{
    ChatMessage, DailyObjectCounts, MentionGroup, MentionMessage, SingleChat, WorkbenchData,
};
pub use query::{CHAT_MESSAGE_LIMIT, load_chat_messages, load_workbench_data, shard_of};
