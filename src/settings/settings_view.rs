//! 设置页：顶部用 gpui-kit 的 Tabs 把配置分成「外观 / 快捷键 / 自动发现 / 存储」
//! 四组；每组仍复用原来的配置面板与输入状态。
//!
//! 开关类配置改完立即生效；需要打字的三项（间隔、批次、令牌）配一个显式的
//! 「应用」，并在旁边显示**当前生效值**——否则用户改完数字、忘了应用，
//! 界面上看不出差别。
//!
//! 数据位置那一块不太一样：它改的是数据本身放在哪，所以走的是「选目录 →
//! 搬家」这条实打实的路（见 [`Library::relocate`]）。新位置已经有数据时不替
//! 用户做主，摆出三种处理办法让他挑。

use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState, NumberInput},
    notification::Notification,
    switch::Switch,
    tab::{Tab, TabBar},
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::discovery::model::DiscoverySettings;
use crate::library::{Library, SaveState};
use crate::s3::config::{DEFAULT_BUCKET, DEFAULT_REGION};
use crate::s3::{self, Mode, RemoteS3, S3UiState};
use crate::shared::relocate::MoveStrategy;
use crate::shared::text::copyable;
use crate::theme::{self, AppTheme};

use super::shortcuts_panel::ShortcutSettingsPanel;

/// 打字类配置的提交入口。三个字段共用一个方法，校验规则也集中在一处。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Interval,
    Batch,
    Token,
}

/// 设置页顶部的配置分组。固定顺序与 `ALL` 一致，页签索引由它推导。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Appearance,
    Shortcuts,
    Discovery,
    Storage,
}

impl SettingsTab {
    const ALL: [SettingsTab; 4] = [
        Self::Appearance,
        Self::Shortcuts,
        Self::Discovery,
        Self::Storage,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Appearance => "外观",
            Self::Shortcuts => "快捷键",
            Self::Discovery => "自动发现",
            Self::Storage => "存储",
        }
    }

    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|tab| *tab == self)
            .expect("每个分组都在 ALL 里")
    }

    fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }
}

/// 令牌输入的统一清洗：全空白等同于「清除」。
fn clean_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// 一块带边框的设置面板。返回具体类型：下面还要往上挂「怎么处理已有数据」那一块。
fn panel(radius: Pixels, border: Hsla, child: impl IntoElement) -> Div {
    v_flex()
        .gap_3()
        .p_4()
        .rounded(radius)
        .border_1()
        .border_color(border)
        .child(child)
}

/// 面板标题 + 说明。
fn heading(title: &str, hint: &str, muted: Hsla) -> impl IntoElement {
    v_flex()
        .gap_1()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_string()),
        )
        .child(div().text_xs().text_color(muted).child(hint.to_string()))
}

/// 一行带左侧标签的输入框。
fn labeled_input(label: &'static str, input: &Entity<InputState>, muted: Hsla) -> Div {
    h_flex()
        .gap_2()
        .items_center()
        .child(div().w(px(96.)).text_xs().text_color(muted).child(label))
        .child(div().flex_1().min_w_0().child(Input::new(input)))
}

pub struct SettingsView {
    library: Entity<Library>,
    s3_ui: Entity<S3UiState>,
    interval: Entity<InputState>,
    batch: Entity<InputState>,
    token: Entity<InputState>,
    s3_endpoint: Entity<InputState>,
    s3_region: Entity<InputState>,
    s3_bucket: Entity<InputState>,
    s3_access_key: Entity<InputState>,
    s3_secret_key: Entity<InputState>,
    s3_prefix: Entity<InputState>,
    /// 正在执行 S3 连接测试/切换/同步，按钮暂时不可点。
    s3_busy: bool,
    /// 最近一次 S3 操作（测试/切换）的错误；成功或重新操作时清空。
    s3_action_error: Option<String>,
    shortcuts: Entity<ShortcutSettingsPanel>,
    /// 选好了、但那边已经有数据，等用户挑怎么处理的那个目录。
    pending_target: Option<PathBuf>,
    /// 当前选中的配置分组。
    active_tab: SettingsTab,
    /// 设置内容区的滚动位置；切换分组时回到顶部。
    scroll_handle: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl SettingsView {
    pub fn new(
        library: Entity<Library>,
        s3_ui: Entity<S3UiState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = library.read(cx).settings().clone();

        let interval = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(settings.effective_interval_minutes().to_string())
                .submit_on_enter(true)
        });
        let batch = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(settings.metadata_batch.to_string())
                .submit_on_enter(true)
        });
        let token = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("ghp_…（可选）")
                .default_value(settings.token().unwrap_or_default())
                .submit_on_enter(true)
        });
        let s3_config = s3::config();
        let s3_remote = s3_config.remote.clone().unwrap_or_default();
        let s3_endpoint = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("https://s3.example.com")
                .default_value(s3_remote.endpoint.clone())
        });
        let s3_region = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(DEFAULT_REGION)
                .default_value(if s3_remote.region.is_empty() {
                    DEFAULT_REGION.to_string()
                } else {
                    s3_remote.region.clone()
                })
        });
        let s3_bucket = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(DEFAULT_BUCKET)
                .default_value(s3_config.bucket.clone())
        });
        let s3_access_key = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Access Key")
                .default_value(s3_remote.access_key.clone())
        });
        let s3_secret_key = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Secret Key")
                .default_value(s3_remote.secret_key.clone())
        });
        let s3_prefix = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("可空，如 workspace")
                .default_value(s3_config.prefix.clone())
        });
        let shortcuts = cx.new(ShortcutSettingsPanel::new);

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.observe(&library, |_, _, cx| cx.notify()));
        subscriptions.push(cx.observe(&s3_ui, |_, _, cx| cx.notify()));
        // 主题切换时重绘。
        subscriptions.push(cx.observe_global::<gpui_kit::base::Theme>(|_, cx| cx.notify()));
        for (field, state) in [
            (Field::Interval, interval.clone()),
            (Field::Batch, batch.clone()),
            (Field::Token, token.clone()),
        ] {
            subscriptions.push(cx.subscribe_in(
                &state,
                window,
                move |this, _, event, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.apply(field, window, cx);
                    }
                },
            ));
        }

        Self {
            library,
            s3_ui,
            interval,
            batch,
            token,
            s3_endpoint,
            s3_region,
            s3_bucket,
            s3_access_key,
            s3_secret_key,
            s3_prefix,
            s3_busy: false,
            s3_action_error: None,
            shortcuts,
            pending_target: None,
            active_tab: SettingsTab::Appearance,
            scroll_handle: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    /// 切换配置分组。各分组的输入框与面板状态都保留在 `SettingsView` 上，
    /// 这里只换显示内容，并把滚动位置拉回顶部。
    fn select_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        if self.active_tab == tab {
            return;
        }
        self.active_tab = tab;
        self.scroll_handle.set_offset(Point::default());
        cx.notify();
    }

    fn mutate(&mut self, f: impl FnOnce(&mut DiscoverySettings), cx: &mut Context<Self>) {
        self.library.update(cx, |library, cx| {
            let mut settings = library.settings().clone();
            f(&mut settings);
            library.update_settings(settings);
            cx.notify();
        });
    }

    /// 把输入框里的文字提交成配置。解析不了就明说，不动现有配置。
    fn apply(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        match field {
            Field::Interval => {
                let raw = self.interval.read(cx).value().to_string();
                match raw.trim().parse::<u32>() {
                    Ok(minutes) if minutes >= 1 => {
                        self.mutate(|settings| settings.interval_minutes = minutes, cx);
                        // 合法写法很多（"007"、" 10 "），回显统一成生效值。
                        let effective = self
                            .library
                            .read(cx)
                            .settings()
                            .effective_interval_minutes();
                        self.interval.update(cx, |state, cx| {
                            state.set_value(effective.to_string(), window, cx)
                        });
                        window.push_notification(
                            Notification::success(format!("发现间隔已设为 {effective} 分钟")),
                            cx,
                        );
                    }
                    _ => window.push_notification(
                        Notification::error("间隔需要是不小于 1 的整数（分钟）"),
                        cx,
                    ),
                }
            }
            Field::Batch => {
                let raw = self.batch.read(cx).value().to_string();
                match raw.trim().parse::<u32>() {
                    Ok(batch) => {
                        self.mutate(|settings| settings.metadata_batch = batch, cx);
                        let effective = self.library.read(cx).settings().metadata_batch;
                        self.batch.update(cx, |state, cx| {
                            state.set_value(effective.to_string(), window, cx)
                        });
                        let note = if effective == 0 {
                            "批次设为 0：不再自动补全元数据".to_string()
                        } else {
                            format!("每轮最多补全 {effective} 个仓库")
                        };
                        window.push_notification(Notification::success(note), cx);
                    }
                    Err(_) => window.push_notification(
                        Notification::error("批次需要是整数，0 表示不自动补全"),
                        cx,
                    ),
                }
            }
            Field::Token => {
                let raw = self.token.read(cx).value().to_string();
                let cleaned = clean_token(&raw);
                let present = cleaned.is_some();
                self.mutate(|settings| settings.github_token = cleaned, cx);
                // 遮罩字段回显原文字没有意义，清空才是「已保存」的准确反馈。
                self.token
                    .update(cx, |state, cx| state.set_value("", window, cx));
                let note = if present {
                    "令牌已保存，接口配额提升到 5000 次/小时"
                } else {
                    "令牌已清除，回到未认证的 60 次/小时"
                };
                window.push_notification(Notification::success(note), cx);
            }
        }
    }

    /// 弹系统目录选择框，选完交给 [`Self::consider_target`]。
    ///
    /// 选择框本身是异步的，所以挂个任务等它。等不到（用户取消、或者弹窗打不开）
    /// 就什么都不做——取消是正常操作，不该弹提示。
    fn pick_directory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选作数据目录".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let picked = match receiver.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                _ => None,
            };
            if let Some(dir) = picked {
                let _ =
                    this.update_in(cx, |this, window, cx| this.consider_target(dir, window, cx));
            }
        })
        .detach();
    }

    /// 目标位置拿到手之后：那边是空的就直接搬，已经有数据就先摆出三个选择。
    fn consider_target(&mut self, target: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if Library::target_has_data(&target) {
            self.pending_target = Some(target);
            cx.notify();
            return;
        }
        self.relocate(target, MoveStrategy::Overwrite, window, cx);
    }

    /// 真的动手搬。搬完（或者没搬成）都给一句准话。
    fn relocate(
        &mut self,
        target: PathBuf,
        strategy: MoveStrategy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let outcome = self.library.update(cx, |library, cx| {
            let outcome = library.relocate(&target, strategy);
            cx.notify();
            outcome
        });

        match outcome {
            Ok(report) => {
                self.pending_target = None;
                window.push_notification(Notification::success(report.note()), cx);
            }
            // 失败时把待选的那个位置留着：换一个处理办法再试一次是最可能的下一步。
            Err(error) => window.push_notification(Notification::error(error), cx),
        }
        cx.notify();
    }

    /// 从输入框收集远程 S3 配置。校验交给 `s3` 模块统一做。
    fn collect_s3_remote(&self, cx: &App) -> RemoteS3 {
        RemoteS3 {
            endpoint: self.s3_endpoint.read(cx).value().trim().to_string(),
            region: self.s3_region.read(cx).value().trim().to_string(),
            access_key: self.s3_access_key.read(cx).value().trim().to_string(),
            secret_key: self.s3_secret_key.read(cx).value().trim().to_string(),
            path_style: true,
        }
    }

    fn collect_s3_bucket(&self, cx: &App) -> String {
        let value = self.s3_bucket.read(cx).value().trim().to_string();
        if value.is_empty() {
            DEFAULT_BUCKET.to_string()
        } else {
            value
        }
    }

    fn collect_s3_prefix(&self, cx: &App) -> String {
        self.s3_prefix.read(cx).value().trim().to_string()
    }

    /// 测试远程 S3 连接，不修改当前配置。
    fn test_s3(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.s3_busy {
            return;
        }
        let remote = self.collect_s3_remote(cx);
        let bucket = self.collect_s3_bucket(cx);
        self.s3_busy = true;
        self.s3_action_error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { s3::test_remote(remote, bucket) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.s3_busy = false;
                match result {
                    Ok(message) => window.push_notification(Notification::success(message), cx),
                    Err(error) => {
                        this.s3_action_error = Some(error.to_string());
                        window.push_notification(Notification::error(error.to_string()), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 保存远程配置并切换为远程模式（首次会把本地数据同步到远程）。
    fn enable_s3(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.s3_busy {
            return;
        }
        let remote = self.collect_s3_remote(cx);
        let bucket = self.collect_s3_bucket(cx);
        let prefix = self.collect_s3_prefix(cx);
        self.s3_busy = true;
        self.s3_action_error = None;
        self.s3_ui.update(cx, |ui, cx| {
            ui.begin_operation("正在启用远程 S3…", cx);
        });
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { s3::enable_remote(remote, bucket, prefix) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.s3_busy = false;
                this.s3_ui.update(cx, |ui, cx| ui.finish_operation(cx));
                match result {
                    Ok(report) => {
                        let message = if report.restart_required {
                            "已切换为远程 S3；远端数据库与本地不同，重启应用后以远端为准"
                                .to_string()
                        } else if report.uploaded > 0 {
                            format!(
                                "已把本地数据同步到远程 S3（{} 个对象），远程现为权威存储",
                                report.uploaded
                            )
                        } else {
                            "已切换为远程 S3，本地数据作为热缓存".to_string()
                        };
                        window.push_notification(Notification::success(message), cx);
                    }
                    Err(error) => {
                        this.s3_action_error = Some(error.to_string());
                        window.push_notification(Notification::error(error.to_string()), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 切回内嵌 S3。
    fn disable_s3(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.s3_busy {
            return;
        }
        self.s3_busy = true;
        self.s3_action_error = None;
        self.s3_ui.update(cx, |ui, cx| {
            ui.begin_operation("正在检查本地磁盘空间…", cx);
        });
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { s3::disable_remote() })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.s3_busy = false;
                this.s3_ui.update(cx, |ui, cx| ui.finish_operation(cx));
                match result {
                    Ok(()) => {
                        window.push_notification(
                            Notification::success("已切回内嵌 S3（本地模式）"),
                            cx,
                        );
                    }
                    Err(error) => {
                        this.s3_action_error = Some(error.to_string());
                        window.push_notification(Notification::error(error.to_string()), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 顶栏：左边是落盘状态，右边是配置分组页签。页签用 gpui-kit 的
    /// `TabBar` / `Tab`，选中项由 `active_tab` 控制；切换时由
    /// [`Self::select_tab`] 更新状态并把滚动位置拉回顶部。
    fn render_header(
        &self,
        save_text: String,
        save_failed: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (muted, warning) = {
            let theme = cx.theme();
            (theme.muted_foreground, theme.warning)
        };

        // TabBar 的下划线样式自带底部发丝线，正好当顶栏与内容区的分界；
        // 左右留白放在 TabBar 自己身上，让分界线铺满整行。
        TabBar::new("settings-tabs")
            .underline()
            .small()
            .w_full()
            .flex_none()
            .px_6()
            .selected_index(self.active_tab.index())
            .prefix(
                div()
                    .flex_none()
                    .pr_6()
                    .text_xs()
                    .text_color(if save_failed { warning } else { muted })
                    .child(save_text),
            )
            .children(
                SettingsTab::ALL
                    .into_iter()
                    .map(|tab| Tab::new().label(tab.label())),
            )
            .on_click(cx.listener(|this, index, _, cx| {
                if let Some(tab) = SettingsTab::from_index(*index) {
                    this.select_tab(tab, cx);
                }
            }))
            .into_any_element()
    }

    /// 外观：跟随系统 / 亮色 / 暗色三个入口，点一下就切，选择会记下来下次启动跟着走。
    /// 顶栏那个小按钮走的是同一条路（`theme::toggle`），这里能直接选。
    fn render_appearance_panel(&self, cx: &mut Context<Self>) -> Div {
        let (border, muted, radius) = {
            let theme = cx.theme();
            (theme.border, theme.muted_foreground, theme.radius)
        };
        let current_theme = theme::current_mode();
        let current_is_dark = theme::is_dark(cx);

        panel(
            radius,
            border,
            v_flex()
                .gap_2()
                .child(heading(
                    "外观",
                    "界面的颜色主题。跟随系统时会随系统外观切换；手动选择会记住，下次启动接着用。",
                    muted,
                ))
                .child(
                    h_flex()
                        .gap_2()
                        .child({
                            let button = Button::new("theme-system")
                                .icon(IconName::Monitor)
                                .label("跟随系统");
                            if current_theme == AppTheme::System {
                                button.primary()
                            } else {
                                button.outline()
                            }
                            .on_click(cx.listener(
                                |_, _, window, cx| {
                                    theme::apply(AppTheme::System, Some(window), cx);
                                    theme::persist(AppTheme::System);
                                },
                            ))
                        })
                        .child({
                            let button =
                                Button::new("theme-light").icon(IconName::Sun).label("亮色");
                            if current_theme == AppTheme::Light {
                                button.primary()
                            } else {
                                button.outline()
                            }
                            .on_click(cx.listener(
                                |_, _, window, cx| {
                                    theme::apply(AppTheme::Light, Some(window), cx);
                                    theme::persist(AppTheme::Light);
                                },
                            ))
                        })
                        .child({
                            let button =
                                Button::new("theme-dark").icon(IconName::Moon).label("暗色");
                            if current_theme == AppTheme::Dark {
                                button.primary()
                            } else {
                                button.outline()
                            }
                            .on_click(cx.listener(
                                |_, _, window, cx| {
                                    theme::apply(AppTheme::Dark, Some(window), cx);
                                    theme::persist(AppTheme::Dark);
                                },
                            ))
                        })
                        .child(div().text_xs().text_color(muted).child(
                            match (current_theme, current_is_dark) {
                                (AppTheme::System, true) => "当前：跟随系统（暗色）",
                                (AppTheme::System, false) => "当前：跟随系统（亮色）",
                                (_, true) => "当前：暗色",
                                (_, false) => "当前：亮色",
                            },
                        )),
                ),
        )
    }

    /// 快捷键：列表很长，单独占一组；面板状态由 `ShortcutSettingsPanel` 持有，
    /// 切换分组不会丢掉正在录制或已展开的状态。
    fn render_shortcuts_panel(&self, cx: &mut Context<Self>) -> Div {
        let (border, radius) = {
            let theme = cx.theme();
            (theme.border, theme.radius)
        };
        panel(radius, border, self.shortcuts.clone())
    }

    /// 自动发现：开关、发现间隔、每轮补全的仓库数和 GitHub 令牌。
    fn render_discovery_panels(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (auto_discover, interval_minutes, batch, has_token) = {
            let library = self.library.read(cx);
            let settings = library.settings();
            (
                settings.auto_discover,
                settings.effective_interval_minutes(),
                settings.metadata_batch,
                settings.token().is_some(),
            )
        };
        let (border, muted, radius) = {
            let theme = cx.theme();
            (theme.border, theme.muted_foreground, theme.radius)
        };

        let auto_panel = panel(
            radius,
            border,
            v_flex().gap_2().child(
                h_flex()
                    .gap_3()
                    .justify_between()
                    .child(heading(
                        "自动发现",
                        "开着的时候，后台按下面的间隔抓取所有启用的发现地址；关掉只保留手动运行。",
                        muted,
                    ))
                    .child({
                        let library = self.library.clone();
                        Switch::new("auto-discover")
                            .checked(auto_discover)
                            .on_change(move |checked, _, cx| {
                                library.update(cx, |library, cx| {
                                    let mut settings = library.settings().clone();
                                    settings.auto_discover = *checked;
                                    library.update_settings(settings);
                                    cx.notify();
                                });
                            })
                    }),
            ),
        );

        let interval_panel = panel(
            radius,
            border,
            v_flex()
                .gap_2()
                .child(heading("发现间隔", "单位分钟，最小 1 分钟。", muted))
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            div().w(px(180.)).child(
                                NumberInput::new(&self.interval)
                                    .suffix(div().text_xs().text_color(muted).child("分钟")),
                            ),
                        )
                        .child(
                            Button::new("apply-interval")
                                .label("应用")
                                .outline()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply(Field::Interval, window, cx);
                                })),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(format!("当前生效：{interval_minutes} 分钟")),
                        ),
                ),
        );

        let batch_panel = panel(
            radius,
            border,
            v_flex()
                .gap_2()
                .child(heading(
                    "每轮补全的仓库数",
                    "GitHub 未认证接口每小时只有 60 次请求，积压的元数据要分批消化。0 表示不自动补全。",
                    muted,
                ))
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            div().w(px(180.)).child(
                                NumberInput::new(&self.batch)
                                    .suffix(div().text_xs().text_color(muted).child("个")),
                            ),
                        )
                        .child(
                            Button::new("apply-batch")
                                .label("应用")
                                .outline()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply(Field::Batch, window, cx);
                                })),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(format!("当前生效：{batch} 个")),
                        ),
                ),
        );

        let token_panel = panel(
            radius,
            border,
            v_flex()
                .gap_2()
                .child(heading(
                    "GitHub 访问令牌",
                    "可选。填了之后接口配额从 60 次/小时提到 5000；令牌只存在本地数据库里。",
                    muted,
                ))
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(Input::new(&self.token)))
                        .child(
                            Button::new("apply-token")
                                .label("保存")
                                .outline()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply(Field::Token, window, cx);
                                })),
                        )
                        .child(
                            Button::new("open-token-settings")
                                .icon(IconName::ExternalLink)
                                .label("去申请")
                                .ghost()
                                .tooltip("在浏览器里打开 GitHub 的令牌页面")
                                .on_click(|_, _, cx| {
                                    // 给的是令牌列表页而不是「新建」页：已经有令牌的人
                                    // 走到这里就不必再走一遍创建流程。
                                    cx.open_url("https://github.com/settings/tokens");
                                }),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(if has_token {
                            "当前：已设置。清空输入框再保存即可移除。"
                        } else {
                            "当前：未设置。"
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(
                            "申请：GitHub → Settings → Developer settings → Personal access tokens。\
                             两种类型都能用，而且都不用勾权限：classic 不勾 scope 时只能读公开信息，\
                             fine-grained 的公开仓库只读则是令牌自带的。",
                        ),
                ),
        );

        vec![
            auto_panel.into_any_element(),
            interval_panel.into_any_element(),
            batch_panel.into_any_element(),
            token_panel.into_any_element(),
        ]
    }

    /// 存储：远程 S3 配置与数据位置放在同一组。
    fn render_storage_panels(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (repo_count, source_count, path, data_dir) = {
            let library = self.library.read(cx);
            (
                library.repo_count(),
                library.sources().len(),
                library.path().display().to_string(),
                library.dir().to_path_buf(),
            )
        };
        let (border, muted, radius, warning) = {
            let theme = cx.theme();
            (
                theme.border,
                theme.muted_foreground,
                theme.radius,
                theme.warning,
            )
        };

        // S3 存储：默认内嵌 S3；配置远程后以远程为准、本地为热缓存。
        let s3_status = self.s3_ui.read(cx).status().clone();
        let s3_mode_text = match s3_status.mode {
            Mode::Embedded => {
                let endpoint = s3_status
                    .embedded_endpoint
                    .clone()
                    .unwrap_or_else(|| "未启动".to_string());
                format!("当前：内嵌 S3（{endpoint}）")
            }
            Mode::Remote => format!(
                "当前：远程 S3（{} / {}）",
                s3_status.remote_endpoint.clone().unwrap_or_default(),
                s3_status.bucket
            ),
        };
        let mut s3_buttons = h_flex()
            .gap_2()
            .child(
                Button::new("s3-test")
                    .label("测试连接")
                    .outline()
                    .disabled(self.s3_busy)
                    .on_click(cx.listener(|this, _, window, cx| this.test_s3(window, cx))),
            )
            .child(
                Button::new("s3-enable")
                    .label("保存并启用远程 S3")
                    .primary()
                    .disabled(self.s3_busy)
                    .on_click(cx.listener(|this, _, window, cx| this.enable_s3(window, cx))),
            );
        if s3_status.mode == Mode::Remote {
            s3_buttons = s3_buttons.child(
                Button::new("s3-disable")
                    .label("切回内嵌 S3")
                    .ghost()
                    .disabled(self.s3_busy)
                    .on_click(cx.listener(|this, _, window, cx| this.disable_s3(window, cx))),
            );
        }
        let s3_panel = panel(
            radius,
            border,
            v_flex()
                .gap_2()
                .child(heading(
                    "S3 存储",
                    "未配置时使用内嵌 S3（本机回环服务，对象直接映射到本地数据目录）。\
                     配置远程 S3 后，首次会把本地数据同步到远程；之后以远程为准，\
                     本地目录只作为热数据缓存。附件文件也保存在 S3 存储中，可在左侧「S3 存储」\
                     页浏览、预览和下载，也可在待办备注里直接从 S3 存储插入。",
                    muted,
                ))
                .child(div().text_xs().text_color(muted).child(s3_mode_text))
                .child(labeled_input("服务地址", &self.s3_endpoint, muted))
                .child(labeled_input("区域", &self.s3_region, muted))
                .child(labeled_input("Bucket", &self.s3_bucket, muted))
                .child(labeled_input("Access Key", &self.s3_access_key, muted))
                .child(labeled_input("Secret Key", &self.s3_secret_key, muted))
                .child(labeled_input("前缀", &self.s3_prefix, muted))
                .child(s3_buttons)
                .when(self.s3_busy, |this| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child("正在连接并同步，请稍候…"),
                    )
                })
                .when_some(s3_status.last_sync.clone(), |this, last| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(format!("上次同步：{last}")),
                    )
                })
                .when_some(
                    s3_status
                        .last_error
                        .clone()
                        .or_else(|| self.s3_action_error.clone()),
                    |this, error| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(warning)
                                .child(format!("同步错误：{error}")),
                        )
                    },
                )
                .when(s3_status.pending_restart, |this| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(warning)
                            .child("远端数据库已更新，重启应用后生效。"),
                    )
                }),
        );

        // 数据位置：路径是要能抄走的（备份、排查都要它），改位置的入口也在这儿。
        let mut data_panel = panel(
            radius,
            border,
            v_flex()
                .gap_2()
                .child(heading(
                    "数据位置",
                    "仓库、分类、标签、发现地址和这里的配置都在一个 SQLite 库里。\
                     默认放在系统给应用数据留的位置（Windows 上是 C 盘的用户目录），可以搬到别的盘。",
                    muted,
                ))
                .child(
                    v_flex()
                        .gap_1()
                        .child(
                            div().text_xs().text_color(muted).child(format!(
                                "{repo_count} 个仓库 · {source_count} 个发现地址"
                            )),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(copyable(format!("数据库：{path}"))),
                        ),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("choose-data-dir")
                                .icon(IconName::FolderOpen)
                                .label("更改位置")
                                .outline()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.pick_directory(window, cx);
                                })),
                        )
                        .child({
                            let dir = data_dir.clone();
                            Button::new("reveal-data-dir")
                                .icon(IconName::Folder)
                                .label("打开所在文件夹")
                                .ghost()
                                .on_click(move |_, _, cx| cx.reveal_path(&dir))
                        }),
                ),
        );

        // 新位置已经有数据：摆出三种处理办法，各自带一句后果说明。
        if let Some(target) = self.pending_target.clone() {
            data_panel = data_panel.child(
                v_flex()
                    .gap_2()
                    .p_3()
                    .rounded(radius)
                    .border_1()
                    .border_color(warning)
                    .child(div().text_sm().child(format!(
                        "{} 里已经有一份数据了，要怎么处理？",
                        target.display()
                    )))
                    .children(MoveStrategy::ALL.into_iter().map(|strategy| {
                        let target = target.clone();
                        h_flex()
                            .gap_2()
                            .items_start()
                            .child(
                                Button::new(match strategy {
                                    MoveStrategy::UseNewOnly => "relocate-use-new",
                                    MoveStrategy::Overwrite => "relocate-overwrite",
                                    MoveStrategy::Merge => "relocate-merge",
                                })
                                .label(strategy.label())
                                .outline()
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.relocate(target.clone(), strategy, window, cx);
                                    },
                                )),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(strategy.hint().to_string()),
                            )
                            .into_any_element()
                    }))
                    .child(
                        Button::new("cancel-relocate")
                            .label("取消")
                            .ghost()
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pending_target = None;
                                cx.notify();
                            })),
                    ),
            );
        }

        vec![s3_panel.into_any_element(), data_panel.into_any_element()]
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (background, foreground) = {
            let theme = cx.theme();
            (theme.background, theme.foreground)
        };
        let save_state = self.library.read(cx).save_state().clone();
        let save_text = match &save_state {
            SaveState::Untouched => "配置尚未写入磁盘".to_string(),
            SaveState::Saved => "配置已写入磁盘".to_string(),
            SaveState::Failed(error) => format!("配置写入失败：{error}"),
        };
        let save_failed = matches!(save_state, SaveState::Failed(_));

        let header = self.render_header(save_text, save_failed, cx);
        let panels: Vec<AnyElement> = match self.active_tab {
            SettingsTab::Appearance => vec![self.render_appearance_panel(cx).into_any_element()],
            SettingsTab::Shortcuts => vec![self.render_shortcuts_panel(cx).into_any_element()],
            SettingsTab::Discovery => self.render_discovery_panels(cx),
            SettingsTab::Storage => self.render_storage_panels(cx),
        };

        v_flex()
            .id("settings-root")
            .test_support()
            .size_full()
            .min_w_0()
            .bg(background)
            .text_color(foreground)
            .child(header)
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .gap_4()
                    .p_6()
                    // 滚动方法在 `Stateful<Div>` 上，先给容器一个稳定 id。
                    .id("settings-scroll")
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll_handle)
                    .children(panels),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // `use gpui_kit::*` 会把 GPUI 的 `#[gpui::test]` 也带进来，把 std 的
    // `#[test]` 盖掉；显式再导一次标准 prelude 里的那个，恢复原语义。
    use core::prelude::v1::test;

    #[test]
    fn blank_token_clears_instead_of_storing_whitespace() {
        assert_eq!(clean_token(""), None);
        assert_eq!(clean_token("   "), None);
        assert_eq!(clean_token("  ghp_x  ").as_deref(), Some("ghp_x"));
    }
}
