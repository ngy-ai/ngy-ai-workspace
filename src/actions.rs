//! 最小行动页面：把原 `ngy-min-action` 工作区嵌入当前 Dock 工作台。
//!
//! 数据层沿用原应用的 `%LOCALAPPDATA%\ngy-min-action\data.db`、附件目录与
//! `location` 配置，已有目标和行动数据无需迁移。页面只负责打开数据与展示
//! 失败恢复入口；任务、待办与统计的交互仍由 `ngy_min_action::app`
//! 自己的视图管理。

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result};
use gpui_kit::component::{ActiveTheme as _, alert::Alert, button::Button, v_flex};
use gpui_kit::*;
use ngy_min_action::app::MinActionApp;
use ngy_min_action::clock::SystemClock;
use ngy_min_action::common::TICK_INTERVAL_SECS;
use ngy_min_action::config::Bootstrap;
use ngy_min_action::store::Store;

/// 打开原应用的数据目录、数据库与工作区视图。
fn open_min_action() -> Result<MinActionApp> {
    // 幂等：通常已在 main 里初始化；这里兜底保证打开数据库前已完成远端快照拉取。
    let _ = crate::s3::init();
    let bootstrap = Bootstrap::system();
    let data_dir = bootstrap.data_dir();
    std::fs::create_dir_all(&data_dir)
        .with_context(|| format!("无法创建最小行动数据目录：{}", data_dir.display()))?;
    let database = data_dir.join("data.db");
    let store = Store::open(&database)
        .with_context(|| format!("无法打开最小行动数据库：{}", database.display()))?;
    crate::s3::attach_store_backend(&store);
    MinActionApp::with_bootstrap(store, Arc::new(SystemClock), bootstrap)
        .context("无法载入最小行动数据")
}

/// Dock 页面外壳：成功时渲染完整的最小行动工作区，失败时保留可重试的错误页。
pub struct ActionsView {
    inner: Option<Entity<MinActionApp>>,
    error: Option<String>,
    /// 跨日检查任务：定期让最小行动视图执行每日历史待办清理。
    _maintenance_task: Task<()>,
}

impl ActionsView {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            inner: None,
            error: None,
            _maintenance_task: Task::ready(()),
        };
        view.load(cx);
        view
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        match open_min_action() {
            Ok(app) => {
                self.inner = Some(cx.new(|cx| {
                    cx.observe_global::<gpui_kit::base::Theme>(|_, cx| cx.notify())
                        .detach();
                    app
                }));
                self.error = None;
                self.start_maintenance_ticker(cx);
            }
            Err(error) => {
                self.inner = None;
                self.error = Some(format!("{error:#}"));
                self._maintenance_task = Task::ready(());
            }
        }
    }

    /// 启动跨日检查：周期很短，但 `check_daily_maintenance` 每天只会真正查一次库。
    fn start_maintenance_ticker(&mut self, cx: &mut Context<Self>) {
        let interval = Duration::from_secs(TICK_INTERVAL_SECS);
        self._maintenance_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(interval).await;
                let alive = this
                    .update(cx, |view, cx| {
                        if let Some(inner) = view.inner.clone() {
                            inner.update(cx, |app, cx| match app.check_daily_maintenance(cx) {
                                Ok(true) => cx.notify(),
                                Ok(false) => {}
                                Err(error) => {
                                    eprintln!("每日历史待办检查失败：{error:#}");
                                }
                            });
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        });
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.load(cx);
        cx.notify();
    }

    /// 测试用：在隔离的临时目录里打开一份空数据，避免碰真实的最小行动数据。
    #[cfg(test)]
    pub fn new_for_test(cx: &mut Context<Self>) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};

        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ngy-ai-workspace-actions-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let bootstrap = Bootstrap::new(dir.clone());
        let store = Store::open(&dir.join("data.db")).expect("测试应能创建最小行动临时库");
        crate::s3::attach_store_backend(&store);
        let app = MinActionApp::with_bootstrap(store, Arc::new(SystemClock), bootstrap)
            .expect("测试应能构造最小行动视图");
        Self {
            inner: Some(cx.new(|cx| {
                cx.observe_global::<gpui_kit::base::Theme>(|_, cx| cx.notify())
                    .detach();
                app
            })),
            error: None,
            _maintenance_task: Task::ready(()),
        }
    }
}

impl Render for ActionsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(inner) = &self.inner {
            return div()
                .size_full()
                .min_w_0()
                .min_h_0()
                .child(inner.clone())
                .into_any_element();
        }

        let theme = cx.theme();
        let error = self
            .error
            .clone()
            .unwrap_or_else(|| "最小行动数据暂时无法打开，请重试。".to_string());
        let view = cx.entity().downgrade();

        v_flex()
            .id("actions-error")
            .size_full()
            .items_center()
            .justify_center()
            .gap_4()
            .p_8()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                div()
                    .w_full()
                    .max_w(px(560.))
                    .child(Alert::error("actions-load-error", error).title("无法打开最小行动数据")),
            )
            .child(
                Button::new("actions-retry")
                    .label("重试")
                    .on_click(move |_, _, cx| {
                        let _ = view.update(cx, |this, cx| this.retry(cx));
                    }),
            )
            .into_any_element()
    }
}
