//! 个人 Ngy 工作台：钉钉消息、最小行动、开发工具、组件示例与 GitHub 仓库收藏、发现与管理。

/// 窗口标题与导航栏品牌名。
pub const APP_TITLE: &str = "Ngy 工作台";

pub mod actions;
pub mod app;
pub mod command_palette;
pub mod db;
pub mod dingtalk;
pub mod discovery;
pub mod github;
pub mod github_workspace;
pub mod library;
pub mod repos;
pub mod s3;
pub mod settings;
pub mod shared;
pub mod shortcuts;
pub mod taskbar;
pub mod taxonomy;
pub mod theme;
pub mod tray;
pub mod workbench;
