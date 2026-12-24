//! 开发工具箱：本地完成时间戳、JSON、哈希、编码与文本转换。
//!
//! 领域转换集中在 [`convert`]，界面由 [`app::ToyToolsApp`] 统一持有。合并进
//! `ngy-ai-workspace` 后，主题、主窗口与导航都由外层工作台管理，本 crate 不再
//! 维护独立的皮肤偏好或配置文件；具体工具页仍可按需打开独立窗口。

pub mod app;
mod convert;
mod home;
pub mod model;
mod pages;
mod ui;

pub use app::ToyToolsApp;
