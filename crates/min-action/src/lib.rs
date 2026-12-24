//! 最小行动管理系统的领域库与内嵌工作区视图。
//!
//! 领域逻辑、SQLite 存储与调度保持无头可测；[`app`] 提供任务 / 待办 / 统计工作区视图，
//! 由 `ngy-ai-workspace` 作为 Dock 页面嵌入。

pub mod app;
pub mod attachment;
pub mod clock;
pub mod common;
pub mod config;
pub mod model;
pub mod notify;
pub mod palette;
pub mod review;
pub mod schedule;
pub mod storage;
pub mod store;
