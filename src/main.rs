//! 个人 Ngy 工作台：钉钉消息、最小行动、开发工具、组件示例与 GitHub 仓库收藏、发现与管理。
//!
//! release 构建按 Windows 子系统链接，不弹控制台窗口；debug 保留控制台，便于看日志和 panic。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// gpui 的派生宏展开后引用 `gpui::` 路径，这里把 gpui-kit 别名成 gpui。
extern crate gpui_kit as gpui;

use gpui_kit::*;
use ngy_ai_workspace::app::AppShell;
use ngy_ai_workspace::discovery::DiscoveryRunner;
use ngy_ai_workspace::library::Library;
use ngy_ai_workspace::{APP_TITLE, shortcuts, theme, tray};

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx: &mut App| {
            gpui_kit::init(cx);
            // S3 存储层要在打开两个 SQLite 库之前初始化：远程模式下先拉取远端快照。
            let _ = ngy_ai_workspace::s3::init();
            shortcuts::init(cx);
            ngy_min_action::app::install_copy_shortcut(cx);
            // 装自定义 GitHub 风格主题配置并切到上次记住的模式（没记过就默认 Light）。
            theme::initial_setup(cx);

            // 关掉最后一个窗口后退出进程；真正的清理统一放在 on_app_quit，
            // 这样关闭窗口和从托盘菜单退出会走同一条退出路径。
            cx.on_window_closed(|cx, _window_id| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            cx.on_app_quit(|_| {
                tray::shutdown();
                ngy_ai_workspace::s3::flush();
                async {}
            })
            .detach();

            let bounds = Bounds::centered(None, size(px(1180.), px(760.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(920.), px(600.))),
                titlebar: Some(TitlebarOptions {
                    title: Some(APP_TITLE.into()),
                    ..Default::default()
                }),
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, |window, cx| {
                // 领域数据与后台任务都在这一层创建：所有页面共用同一份。
                let library = cx.new(|_| Library::load());
                let runner = cx.new(|cx| DiscoveryRunner::new(library.clone(), cx));
                let shell = cx.new(|cx| AppShell::new(library, runner, window, cx));
                tray::install(window, cx);
                shell
            })
            .detach_and_log_err(cx);
        });
}
