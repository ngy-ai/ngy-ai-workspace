//! 应用外壳：Dock 工作区。
//!
//! 左侧停靠栏放导航面板，中间是七个页面标签页（钉钉、最小行动、开发工具、组件示例、GitHub、S3 存储与设置）；
//! GitHub 页签内部再把仓库、分类、标签、发现收成一行子页签。
//! 页面可以拖动重排、拆成并排分栏，
//! 也能缩放。左栏的宽度、收起与展开都交给 Dock 管，不再自己维护一套分栏状态。
//!
//! 一个窗口只有一个 `Root`（`gpui_kit::open_window` 包住本视图），对话框、通知
//! 这些覆盖层由 `gpui_component::init` 注册到 `Root` 的插件自己画，本视图不再
//! 手动摆那一层。
//!
//! 仓库页内部（列表 / 详情）那一刀仍在 `repos_view` 里。

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    dock::{
        BasePanel, DockArea, DockEvent, DockLayout, DockPlacement, DockSkin, PaneRef,
        Panel as DockPanel, PanelEvent, PanelId, panel_handle,
    },
    h_flex,
    popover::Popover,
    sidebar::{Sidebar, SidebarCollapsible, SidebarHeader, SidebarMenuItem},
    status_bar::StatusBar,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use std::rc::Rc;

use crate::actions::ActionsView;
use crate::discovery::runner::{DiscoveryRunner, RunPhase};
use crate::github_workspace::{GithubTab, GithubWorkspace};
use crate::library::{Library, SaveState};
use crate::s3::{self, Mode, S3BrowserView, S3UiState};
use crate::settings::SettingsView;
use crate::shared::text::copyable;
use crate::shortcuts::{
    OpenCommandPalette, ShowActions, ShowDingTalk, ShowGallery, ShowGithub, ShowS3, ShowSettings,
    ShowToolbox,
};
use crate::workbench::Workbench;
use ngy_component_gallery::ComponentGallery;
use ngy_toy_tools::ToyToolsApp;

/// 左侧导航停靠栏一开始有多宽。拖过之后以拖出来的为准。
const SIDEBAR_WIDTH: f32 = 208.;
/// 中央工作区至少留多宽多高，免得侧栏被拖到把页面压扁。
const CENTER_MIN_WIDTH: f32 = 560.;
const CENTER_MIN_HEIGHT: f32 = 320.;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    DingTalk,
    Actions,
    Toolbox,
    Gallery,
    Github,
    S3,
    Settings,
}

impl Page {
    fn title(&self) -> &'static str {
        match self {
            Self::DingTalk => "钉钉",
            Self::Actions => "最小行动",
            Self::Toolbox => "开发工具",
            Self::Gallery => "组件示例",
            Self::Github => "GitHub",
            Self::S3 => "S3 存储",
            Self::Settings => "设置",
        }
    }

    fn icon(&self) -> IconName {
        match self {
            Self::DingTalk => IconName::MessagesSquare,
            Self::Actions => IconName::ListTodo,
            Self::Toolbox => IconName::Wrench,
            Self::Gallery => IconName::Boxes,
            Self::Github => IconName::Github,
            Self::S3 => IconName::Cloud,
            Self::Settings => IconName::Settings,
        }
    }

    /// Dock 持久化 / 识别面板用的稳定名字，不能随界面文案改。
    fn panel_name(&self) -> &'static str {
        match self {
            Self::DingTalk => "dingtalk",
            Self::Actions => "actions",
            Self::Toolbox => "toolbox",
            Self::Gallery => "gallery",
            Self::Github => "github",
            Self::S3 => "s3",
            Self::Settings => "settings",
        }
    }
}

/// 把一个功能页包装成 Dock 面板：标题栏显示图标与页名，内容交给原视图。
///
/// 包装层只负责 Dock 需要的那几样（面板身份、焦点、标题、是否绘制标题栏），
/// 原来的页面视图不关心自己被摆在哪。
struct PagePanel {
    page: Page,
    view: AnyView,
    focus_handle: FocusHandle,
}

impl PagePanel {
    fn new(page: Page, view: AnyView, cx: &mut Context<Self>) -> Self {
        Self {
            page,
            view,
            focus_handle: cx.focus_handle(),
        }
    }
}

impl EventEmitter<PanelEvent> for PagePanel {}

impl Focusable for PagePanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for PagePanel {
    fn panel_name(&self) -> &'static str {
        self.page.panel_name()
    }

    /// 七个页面是固定目的地，只能切换、拖动与分栏，不提供关闭。
    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl DockPanel for PagePanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .items_center()
            .gap_1()
            .child(Icon::new(self.page.icon()).size_3p5())
            .child(self.page.title())
    }

    /// 页面自带内边距与滚动区，Dock 不再额外加顶部留白。
    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for PagePanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.view.clone()
    }
}

/// 左侧停靠栏里的导航面板：品牌头、七个页面入口（钉钉 / 最小行动 / 开发工具 / 组件示例 /
/// GitHub / S3 存储 / 设置）。
struct NavPages {
    workbench: Entity<Workbench>,
    s3_browser: Entity<S3BrowserView>,
}

struct NavPanel {
    library: Entity<Library>,
    workbench: Entity<Workbench>,
    s3_browser: Entity<S3BrowserView>,
    dock_area: Entity<DockArea>,
    /// 每个页面对应的 Dock 面板 id，点击导航项时拿它去激活对应标签。
    page_panels: Vec<(Page, PanelId)>,
    active: Page,
    /// 上一次从 Dock 里读到的「各组当前激活的页面」，用来识别刚被激活的那一个。
    last_active_pages: Vec<Page>,
    focus_handle: FocusHandle,
    /// 侧栏「命令面板」按钮的焦点；关闭面板后回到这里，键盘命令仍有落点。
    command_palette_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl NavPanel {
    fn new(
        library: Entity<Library>,
        pages: NavPages,
        dock_area: Entity<DockArea>,
        page_panels: Vec<(Page, PanelId)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let subscriptions = vec![
            // 主题全局变更时唤醒导航重绘。
            cx.observe_global::<gpui_kit::base::Theme>(|_, cx| cx.notify()),
            // 快捷键改动后，命令面板按钮的提示要跟着换。
            cx.observe_global::<crate::shortcuts::ShortcutSettings>(|_, cx| cx.notify()),
            cx.subscribe_in(
                &dock_area,
                window,
                |this, _, event: &DockEvent, window, cx| {
                    if matches!(event, DockEvent::LayoutChanged)
                        && this.sync_active_from_dock(window, cx)
                    {
                        cx.notify();
                    }
                },
            ),
        ];

        Self {
            library,
            workbench: pages.workbench,
            s3_browser: pages.s3_browser,
            dock_area,
            page_panels,
            active: Page::DingTalk,
            last_active_pages: vec![Page::DingTalk],
            focus_handle,
            command_palette_focus: cx.focus_handle().tab_stop(true),
            _subscriptions: subscriptions,
        }
    }

    fn panel_id(&self, page: Page) -> Option<PanelId> {
        self.page_panels
            .iter()
            .find(|(candidate, _)| *candidate == page)
            .map(|(_, id)| *id)
    }

    /// 中央区域里每个页签组当前激活的页面，按树序遍历。
    fn active_pages_in_dock(&self, cx: &App) -> Vec<Page> {
        let area = self.dock_area.read(cx);
        let Some(tree) = area.layout(DockPlacement::Center) else {
            return Vec::new();
        };
        let mut pages = Vec::new();
        tree.root().walk(&mut |node| {
            if let PaneRef::Tabs { panels, active_ix } = node.kind() {
                let Some(id) = panels.get(active_ix) else {
                    return;
                };
                if let Some((page, _)) = self.page_panels.iter().find(|(_, panel)| panel == id)
                    && !pages.contains(page)
                {
                    pages.push(*page);
                }
            }
        });
        pages
    }

    /// 用户点标签、拖动分栏之后，把导航高亮同步到刚被激活的页面。
    ///
    /// 多组并排时会有多个激活页：优先选「上次不存在、这次新出现」的那个；没有新的
    /// 但当前高亮页已不在任何激活位置时，退回第一个激活页。
    fn sync_active_from_dock(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let now = self.active_pages_in_dock(cx);
        if now.is_empty() {
            return false;
        }
        let next = now
            .iter()
            .copied()
            .find(|page| !self.last_active_pages.contains(page))
            .or_else(|| (!now.contains(&self.active)).then_some(now[0]))
            .unwrap_or(self.active);
        self.last_active_pages = now;
        if next != self.active {
            self.active = next;
            match next {
                Page::S3 => {
                    self.s3_browser
                        .update(cx, |browser, cx| browser.refresh_on_show(window, cx));
                }
                _ => {}
            }
            true
        } else {
            false
        }
    }

    fn mark_active(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.active != page {
            self.active = page;
            cx.notify();
        }
    }
}

impl EventEmitter<PanelEvent> for NavPanel {}

impl Focusable for NavPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for NavPanel {
    fn panel_name(&self) -> &'static str {
        "navigation"
    }

    fn closable(&self, _: &App) -> bool {
        false
    }

    fn zoomable(&self, _: &App) -> bool {
        false
    }
}

impl DockPanel for NavPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        "导航"
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }

    /// 导航栏自带品牌头，不再套 Dock 的标题栏。
    fn title_bar(&self, _: &App) -> bool {
        false
    }
}

impl Render for NavPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let primary = theme.primary;
        let primary_foreground = theme.primary_foreground;
        let radius = theme.radius;

        let active = self.active;
        let dock_area = self.dock_area.clone();
        let nav = cx.entity().downgrade();
        let workbench = self.workbench.clone();
        let s3_browser = self.s3_browser.clone();
        let library = self.library.clone();
        let command_palette_focus = self.command_palette_focus.clone();
        let command_palette_tooltip = match crate::shortcuts::binding_label(
            cx,
            crate::shortcuts::ShortcutId::OpenCommandPalette,
        ) {
            Some(shortcut) => format!("打开命令面板（{shortcut}）"),
            None => "打开命令面板".to_string(),
        };

        let menu_item = |page: Page| {
            let panel_id = self.panel_id(page);
            let dock_area = dock_area.clone();
            let nav = nav.clone();
            let workbench = workbench.clone();
            let s3_browser = s3_browser.clone();
            SidebarMenuItem::new(page.title())
                .icon(page.icon())
                .active(active == page)
                .on_click(move |_, window, cx: &mut App| {
                    if let Some(panel_id) = panel_id {
                        dock_area.update(cx, |area, cx| area.select_panel(panel_id, window, cx));
                    }
                    if page == Page::DingTalk {
                        workbench.update(cx, |workbench, cx| workbench.focus(window, cx));
                    }
                    if page == Page::S3 {
                        s3_browser.update(cx, |browser, cx| browser.refresh_on_show(window, cx));
                    }
                    // 标签已经激活时 select_panel 不发布局事件，这里补一次高亮同步。
                    _ = nav.update(cx, |this, cx| {
                        if page != Page::DingTalk {
                            this.focus_handle.focus(window, cx);
                        }
                        this.mark_active(page, cx);
                    });
                })
        };

        // 七个顶层页面各一个入口；GitHub 的子页（仓库 / 分类 / 标签 / 发现）只在页内切换。
        let menu = [
            Page::DingTalk,
            Page::Actions,
            Page::Toolbox,
            Page::Gallery,
            Page::Github,
            Page::S3,
            Page::Settings,
        ]
        .into_iter()
        .map(menu_item);

        let sidebar = Sidebar::new("app-sidebar")
            // 收起 / 展开整栏由 Dock 负责，Sidebar 自己不再切到图标态。
            .collapsible(SidebarCollapsible::None)
            .w_full()
            .header(
                SidebarHeader::new().child(
                    v_flex()
                        .w_full()
                        .gap_2()
                        .child(
                            h_flex()
                                .w_full()
                                .gap_2()
                                .items_center()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size_6()
                                        .flex_shrink_0()
                                        .rounded(radius)
                                        .bg(primary)
                                        .text_color(primary_foreground)
                                        .child(Icon::new(IconName::LayoutDashboard).size_3p5()),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .truncate()
                                                .child(crate::APP_TITLE),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(muted)
                                                .truncate()
                                                .child("消息 · 行动 · 收藏 · 工具"),
                                        ),
                                ),
                        )
                        .child(
                            Button::new("open-command-palette")
                                .outline()
                                .small()
                                .w_full()
                                .justify_start()
                                .icon(IconName::Search)
                                .label("命令面板")
                                .tooltip(command_palette_tooltip)
                                .track_focus(&command_palette_focus)
                                .on_click(move |_, window, cx| {
                                    command_palette_focus.focus(window, cx);
                                    crate::command_palette::open(window, library.clone(), cx);
                                }),
                        ),
                ),
            )
            .children(menu);

        // 这一层只为量尺寸：无头窗口里要能量到「侧栏现在到底多宽」。开了特性才存在，
        // 平时是透明的一层。
        div()
            .id("app-sidebar-column")
            .test_support()
            .track_focus(&self.focus_handle)
            .size_full()
            .child(sidebar)
    }
}

pub struct AppShell {
    library: Entity<Library>,
    runner: Entity<DiscoveryRunner>,
    github: Entity<GithubWorkspace>,
    dingtalk: Entity<Workbench>,
    #[cfg_attr(not(test), allow(dead_code))]
    s3_browser: Entity<S3BrowserView>,
    s3_ui: Entity<S3UiState>,
    dock_area: Entity<DockArea>,
    /// 每个页面对应的 Dock 面板 id，导航与快捷键都拿它激活标签。
    page_panels: Vec<(Page, PanelId)>,
    /// 鼠标点到不能聚焦的地方（列表行、正文）时把焦点兜在这里，`Ctrl+C`
    /// 才有一条冒泡到 `Root` 复制动作的路。
    selection_focus: FocusHandle,
    /// 保留外观句柄，避免以后想改 Dock 设置时句柄已经丢掉。
    _skin: Rc<DockSkin>,
    /// 状态栏「同步明细」浮层是否展开。
    s3_sync_popover_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl AppShell {
    pub fn new(
        library: Entity<Library>,
        runner: Entity<DiscoveryRunner>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (dock_area, skin) = DockSkin::dock_area("app-dock", None, window, cx);

        #[cfg(test)]
        let dingtalk = cx.new(|cx| Workbench::new_for_test(window, cx));
        #[cfg(not(test))]
        let dingtalk = cx.new(|cx| Workbench::new(window, cx));
        #[cfg(test)]
        let actions = cx.new(ActionsView::new_for_test);
        #[cfg(not(test))]
        let actions = cx.new(|cx| ActionsView::new(window, cx));
        let toolbox = cx.new(|cx| ToyToolsApp::new(window, cx));
        let gallery = cx.new(ComponentGallery::new);
        let github = cx.new(|cx| GithubWorkspace::new(library.clone(), runner.clone(), window, cx));
        let s3_browser = cx.new(|cx| S3BrowserView::new(s3::manager(), window, cx));
        let s3_ui = cx.new(S3UiState::new);
        let settings = cx.new(|cx| SettingsView::new(library.clone(), s3_ui.clone(), window, cx));

        let page_panels: [(Page, Entity<PagePanel>); 7] = [
            (
                Page::DingTalk,
                cx.new(|cx| PagePanel::new(Page::DingTalk, dingtalk.clone().into(), cx)),
            ),
            (
                Page::Actions,
                cx.new(|cx| PagePanel::new(Page::Actions, actions.into(), cx)),
            ),
            (
                Page::Toolbox,
                cx.new(|cx| PagePanel::new(Page::Toolbox, toolbox.into(), cx)),
            ),
            (
                Page::Gallery,
                cx.new(|cx| PagePanel::new(Page::Gallery, gallery.into(), cx)),
            ),
            (
                Page::Github,
                cx.new(|cx| PagePanel::new(Page::Github, github.clone().into(), cx)),
            ),
            (
                Page::S3,
                cx.new(|cx| PagePanel::new(Page::S3, s3_browser.clone().into(), cx)),
            ),
            (
                Page::Settings,
                cx.new(|cx| PagePanel::new(Page::Settings, settings.into(), cx)),
            ),
        ];

        // 七个页面放在中央同一个标签组里；side 栏只负责切过去。
        let mut center = DockLayout::tabs();
        for (_, panel) in &page_panels {
            center = center.panel_view(panel_handle(panel.clone()), cx);
        }
        dock_area.update(cx, |area, cx| {
            area.set_center(center, window, cx);
            area.set_center_min_size(size(px(CENTER_MIN_WIDTH), px(CENTER_MIN_HEIGHT)), cx);
        });

        let page_panel_ids: Vec<(Page, PanelId)> = page_panels
            .iter()
            .map(|(page, panel)| (*page, PanelId::from(panel.entity_id())))
            .collect();
        let nav = cx.new(|cx| {
            NavPanel::new(
                library.clone(),
                NavPages {
                    workbench: dingtalk.clone(),
                    s3_browser: s3_browser.clone(),
                },
                dock_area.clone(),
                page_panel_ids.clone(),
                window,
                cx,
            )
        });

        dock_area.update(cx, |area, cx| {
            area.set_dock(
                DockPlacement::Left,
                DockLayout::tabs().panel_view(panel_handle(nav), cx),
                window,
                cx,
            );
            area.set_dock_size(DockPlacement::Left, px(SIDEBAR_WIDTH), window, cx);
        });
        skin.set_toggle_button_visible(true, cx);

        let selection_focus = cx.focus_handle().tab_stop(false);
        let subscriptions = vec![
            cx.observe(&library, |_, _, cx| cx.notify()),
            cx.observe(&runner, |_, _, cx| cx.notify()),
            cx.observe(&s3_ui, |_, _, cx| cx.notify()),
            cx.observe_global::<gpui_kit::base::Theme>(|_, cx| cx.notify()),
        ];

        Self {
            library,
            runner,
            github,
            dingtalk,
            s3_browser,
            s3_ui,
            dock_area,
            page_panels: page_panel_ids,
            selection_focus,
            _skin: skin,
            s3_sync_popover_open: false,
            _subscriptions: subscriptions,
        }
    }

    fn show_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel_id) = self
            .page_panels
            .iter()
            .find_map(|(candidate, panel_id)| (*candidate == page).then_some(*panel_id))
        {
            self.dock_area
                .update(cx, |area, cx| area.select_panel(panel_id, window, cx));
        }
        if page == Page::Github {
            self.github
                .update(cx, |workspace, cx| workspace.select(GithubTab::Repos, cx));
        }
        if page == Page::DingTalk {
            self.dingtalk
                .update(cx, |workbench, cx| workbench.focus(window, cx));
        } else if page == Page::S3 {
            self.selection_focus.focus(window, cx);
        } else {
            self.selection_focus.focus(window, cx);
        }
    }

    fn on_open_command_palette(
        &mut self,
        _: &OpenCommandPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        crate::command_palette::open(window, self.library.clone(), cx);
    }

    fn on_show_dingtalk(&mut self, _: &ShowDingTalk, window: &mut Window, cx: &mut Context<Self>) {
        self.show_page(Page::DingTalk, window, cx);
    }

    fn on_show_actions(&mut self, _: &ShowActions, window: &mut Window, cx: &mut Context<Self>) {
        self.show_page(Page::Actions, window, cx);
    }

    fn on_show_toolbox(&mut self, _: &ShowToolbox, window: &mut Window, cx: &mut Context<Self>) {
        self.show_page(Page::Toolbox, window, cx);
    }

    fn on_show_gallery(&mut self, _: &ShowGallery, window: &mut Window, cx: &mut Context<Self>) {
        self.show_page(Page::Gallery, window, cx);
    }

    fn on_show_github(&mut self, _: &ShowGithub, window: &mut Window, cx: &mut Context<Self>) {
        self.show_page(Page::Github, window, cx);
    }

    fn on_show_s3(&mut self, _: &ShowS3, window: &mut Window, cx: &mut Context<Self>) {
        self.show_page(Page::S3, window, cx);
    }

    fn on_show_settings(&mut self, _: &ShowSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.show_page(Page::Settings, window, cx);
    }

    /// 底部状态栏左侧的状态字：在跑什么、或是自动发现开着还是关着。
    fn discovery_status_text(&self, cx: &Context<Self>) -> String {
        let runner = self.runner.read(cx);
        match runner.phase() {
            RunPhase::Running { step } => format!("运行中 · {step}"),
            RunPhase::Idle => {
                if self.library.read(cx).settings().auto_discover {
                    "自动发现已开启".to_string()
                } else {
                    "自动发现已关闭".to_string()
                }
            }
        }
    }

    /// 状态栏里的 S3 同步按钮 + 同步明细浮层。
    fn render_s3_sync_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.s3_sync_popover_open;
        let weak = cx.entity().downgrade();
        let s3_ui = self.s3_ui.clone();
        let (label, icon) = {
            let ui = s3_ui.read(cx);
            let status = ui.status();
            if status.syncing {
                ("同步中", IconName::CloudSync)
            } else if let Some(operation) = ui.operation() {
                if operation.contains("检查") {
                    ("检查中", IconName::HardDriveDownload)
                } else {
                    ("同步中", IconName::CloudSync)
                }
            } else if status.last_error.is_some() {
                ("同步异常", IconName::CircleAlert)
            } else if status.mode == Mode::Remote {
                ("已同步", IconName::CloudCheck)
            } else {
                ("内嵌 S3", IconName::HardDrive)
            }
        };
        let trigger = Button::new("s3-sync-status")
            .ghost()
            .small()
            .icon(icon)
            .label(label)
            .tooltip("查看同步明细")
            .aria_expanded(open);
        Popover::new("s3-sync-popover")
            .anchor(Anchor::BottomRight)
            .arrow(true)
            .trigger(trigger)
            .open(open)
            .on_open_change(move |open, _window, cx| {
                let open = *open;
                let _ = weak.update(cx, |this, cx| {
                    if this.s3_sync_popover_open != open {
                        this.s3_sync_popover_open = open;
                        cx.notify();
                    }
                });
            })
            .content(move |_, _, cx| {
                let ui = s3_ui.read(cx);
                render_sync_details(&ui, &*cx)
            })
            .into_any_element()
    }

    /// 窗口最下方的状态栏：左侧是发现任务状态，右侧是 S3 同步按钮与主题切换。
    fn render_status_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let dark = cx.theme().is_dark();
        let status = self.discovery_status_text(cx);
        let s3_visible = self.s3_ui.read(cx).visible();

        let left = h_flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .child(div().size_2().rounded_full().flex_shrink_0().bg(muted))
            .child(
                div()
                    .min_w_0()
                    .text_xs()
                    .text_color(muted)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(copyable(status)),
            );

        let mut right = h_flex().items_center().gap_1();
        if s3_visible {
            right = right.child(self.render_s3_sync_button(cx));
        }
        right = right.child(
            Button::new("theme-toggle")
                .icon(if dark { IconName::Sun } else { IconName::Moon })
                .ghost()
                .small()
                .tooltip(if dark {
                    "切换到亮色主题"
                } else {
                    "切换到暗色主题"
                })
                .on_click(|_, window, cx| {
                    crate::theme::toggle(window, cx);
                }),
        );

        div()
            .id("app-status-bar")
            .test_support()
            .w_full()
            .flex_none()
            .child(StatusBar::new().w_full().left(left).right(right))
            .into_any_element()
    }
}

impl Render for AppShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let background = theme.background;
        let foreground = theme.foreground;

        let (load_warning, load_note, save_error) = {
            let library = self.library.read(cx);
            let save_error = match library.save_state() {
                SaveState::Failed(error) => Some(error.clone()),
                _ => None,
            };
            (
                library.load_warning().map(str::to_string),
                library.load_note().map(str::to_string),
                save_error,
            )
        };

        // 读取或写库出问题必须一直摆在脸上，不能只在通知里闪一下。迁移这类
        // 「一次性好消息」也走横幅：它只在真的搬迁过的那一次启动里出现。
        let banners: Vec<AnyElement> = [
            load_warning.map(|warning| {
                Alert::warning("library-load-warning", warning)
                    .title("数据库读取异常")
                    .banner()
                    .into_any_element()
            }),
            load_note.map(|note| {
                Alert::info("library-load-note", note)
                    .title("数据已迁移")
                    .banner()
                    .into_any_element()
            }),
            save_error.map(|error| {
                Alert::error("library-save-error", error)
                    .title("数据保存失败")
                    .banner()
                    .into_any_element()
            }),
        ]
        .into_iter()
        .flatten()
        .collect();

        let selection_focus = self.selection_focus.clone();

        v_flex()
            .size_full()
            .min_w_0()
            .bg(background)
            .text_color(foreground)
            .track_focus(&self.selection_focus)
            .on_action(cx.listener(Self::on_open_command_palette))
            .on_action(cx.listener(Self::on_show_dingtalk))
            .on_action(cx.listener(Self::on_show_actions))
            .on_action(cx.listener(Self::on_show_toolbox))
            .on_action(cx.listener(Self::on_show_gallery))
            .on_action(cx.listener(Self::on_show_github))
            .on_action(cx.listener(Self::on_show_s3))
            .on_action(cx.listener(Self::on_show_settings))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if window.focused(cx).is_none() {
                    selection_focus.focus(window, cx);
                }
            })
            .children(banners)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .child(self.dock_area.clone()),
            )
            .child(self.render_status_bar(cx))
    }
}

/// 状态栏「同步明细」浮层的内容。
fn render_sync_details(ui: &S3UiState, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let foreground = theme.foreground;
    let border = theme.border;
    let warning = theme.warning;
    let primary = theme.primary;
    let success = theme.success;
    let radius = theme.radius;
    let status = ui.status();

    let (state_label, state_color, state_icon) = if status.syncing {
        ("同步中", primary, IconName::CloudSync)
    } else if ui.is_busy() {
        ("准备中", primary, IconName::CloudSync)
    } else if status.last_error.is_some() {
        ("同步异常", warning, IconName::CircleAlert)
    } else if status.mode == Mode::Remote {
        ("已同步", success, IconName::CloudCheck)
    } else {
        ("空闲", muted, IconName::HardDrive)
    };

    let row = |label: &'static str, value: String| -> AnyElement {
        h_flex()
            .id(SharedString::from(format!("s3-sync-row-{label}")))
            .test_support()
            .items_start()
            .gap_2()
            .aria_label(format!("{label}：{value}"))
            .child(
                div()
                    .w(px(72.))
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(muted)
                    .child(label),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(foreground)
                    .whitespace_normal()
                    .child(value),
            )
            .into_any_element()
    };

    let endpoint = match status.mode {
        Mode::Remote => status
            .remote_endpoint
            .clone()
            .unwrap_or_else(|| "—".to_string()),
        Mode::Embedded => status
            .embedded_endpoint
            .clone()
            .unwrap_or_else(|| "—".to_string()),
    };

    let mut details = v_flex()
        .id("s3-sync-details")
        .test_support()
        .aria_label("S3 同步明细")
        .w(px(360.))
        .gap_2()
        .child(
            h_flex()
                .items_center()
                .gap_2()
                .child(Icon::new(state_icon).size_4().text_color(state_color))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("S3 同步明细"),
                ),
        )
        .child(row("同步状态", state_label.to_string()))
        .child(row(
            "当前模式",
            match status.mode {
                Mode::Remote => "远程 S3".to_string(),
                Mode::Embedded => "内嵌 S3".to_string(),
            },
        ))
        .child(row("服务地址", endpoint))
        .child(row("Bucket", status.bucket.clone()));

    if status.mode == Mode::Remote || !status.prefix.is_empty() {
        details = details.child(row(
            "前缀",
            if status.prefix.is_empty() {
                "—".to_string()
            } else {
                status.prefix.clone()
            },
        ));
    }
    details = details.child(row(
        "上次同步",
        status
            .last_sync
            .clone()
            .unwrap_or_else(|| "尚未同步".to_string()),
    ));
    if let Some(operation) = ui.operation() {
        details = details.child(row("当前操作", operation.to_string()));
    }
    if let Some(summary) = &status.last_summary {
        details = details.child(row("最近操作", summary.clone()));
    }
    if let Some(error) = &status.last_error {
        details = details.child(
            div()
                .rounded(radius)
                .border_1()
                .border_color(border)
                .p_2()
                .text_xs()
                .text_color(warning)
                .whitespace_normal()
                .child(format!("同步错误：{error}")),
        );
    }
    if status.pending_restart {
        details = details.child(
            div()
                .rounded(radius)
                .border_1()
                .border_color(border)
                .p_2()
                .text_xs()
                .text_color(warning)
                .child("远端数据库已更新，重启应用后生效。"),
        );
    }
    details.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    // `gpui_kit::*` 会把 GPUI 的 `#[gpui::test]` 带进来盖掉 std 的 `#[test]`。
    use crate::repos::Repo;
    use core::prelude::v1::test;
    use gpui_kit::TestAppContext;
    use gpui_kit::component::Root;
    use gpui_kit::test::{TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    /// 一个在临时目录里的空库：这条测试只关心布局，不关心里面有什么。
    fn empty_library(name: &str) -> Library {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "ngy-fav-shell-{name}-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        Library::load_from(dir.join("library.db"))
    }

    fn open_shell(
        cx: &mut TestAppContext,
        name: &str,
        add_repo: bool,
    ) -> (gpui_kit::AnyWindowHandle, Entity<AppShell>) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::shortcuts::install_defaults(cx);
        });

        let slot: Rc<RefCell<Option<Entity<AppShell>>>> = Rc::new(RefCell::new(None));
        let slot_for_window = slot.clone();
        let handle = cx.add_window(move |window, cx| {
            let library = cx.new(|_| {
                let mut library = empty_library(name);
                if add_repo {
                    library.add_repo(Repo::new("owner/alpha".to_string(), None, 1));
                }
                library
            });
            let runner = cx.new(|cx| DiscoveryRunner::new(library.clone(), cx));
            let shell = cx.new(|cx| AppShell::new(library, runner, window, cx));
            *slot_for_window.borrow_mut() = Some(shell.clone());
            Shell {
                root: cx.new(|cx| Root::new(shell, window, cx)),
            }
        });
        (handle.into(), slot.borrow().clone().expect("窗口已经建好"))
    }

    /// 窗口的根。
    ///
    /// `Root` 要摆成窗口的第一层（对话框、通知都往它上面挂），但 `add_window` 要的
    /// 是一个自己实现了 `Render` 的类型，而 `Entity<Root>` 不算——所以套一层壳。
    struct Shell {
        root: Entity<Root>,
    }

    impl Render for Shell {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.root.clone()
        }
    }

    fn sidebar_width(window: &Window) -> Option<f32> {
        window
            .try_find("app-sidebar-column")
            .map(|found| found.bounds().size.width.as_f32())
    }

    /// Dock 工作区：左栏是导航停靠面板，中央七个页面标签；侧栏可拖宽、可收起再展开，
    /// 点导航行切页，GitHub 页签内再切子页，拖得过窄自动收起。
    #[gpui_kit::test]
    fn the_sidebar_is_a_dock_panel_and_pages_are_center_tabs(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);

        let slot: Rc<RefCell<Option<Entity<AppShell>>>> = Rc::new(RefCell::new(None));
        let handle = {
            let slot = slot.clone();
            cx.add_window(move |window, cx| {
                let library = cx.new(|_| empty_library("dock"));
                let runner = cx.new(|cx| DiscoveryRunner::new(library.clone(), cx));
                let shell = cx.new(|cx| AppShell::new(library, runner, window, cx));
                *slot.borrow_mut() = Some(shell.clone());
                Shell {
                    root: cx.new(|cx| Root::new(shell, window, cx)),
                }
            })
        };

        cx.update_window(handle.into(), |_, window, cx| {
            let shell = slot.borrow().clone().expect("窗口已经建好");
            let area = shell.read(cx).dock_area.clone();

            window.render_frame(cx);
            {
                let area = area.read(cx);
                assert!(
                    area.is_dock_open(DockPlacement::Left),
                    "左侧导航停靠栏默认展开"
                );
                let center = area.layout(DockPlacement::Center).expect("中央工作区存在");
                assert_eq!(center.panels().count(), 7, "七个页面都在中央标签组里");
            }
            assert!(
                window.try_find("workbench-root").is_some(),
                "默认显示钉钉工作台"
            );
            assert!(
                window.try_find("repo-list-column").is_none(),
                "默认不显示仓库页"
            );

            // 七个顶层页面各占一行，自上而下排列；GitHub 不再拆成子页入口。
            let labels = [
                "钉钉",
                "最小行动",
                "开发工具",
                "组件示例",
                "GitHub",
                "S3 存储",
                "设置",
            ];
            let mut previous_bottom = None;
            for label in labels {
                let item = window.within("app-sidebar-column").find_by_label(label);
                assert_ne!(
                    item.role(),
                    Some(Role::Group),
                    "{label} 是独立菜单项，不再套 GitHub 分组"
                );
                let bounds = item.bounds();
                if let Some(bottom) = previous_bottom {
                    assert!(
                        bounds.top() >= bottom,
                        "{label} 紧跟在上一项下方：{bounds:?} vs {bottom:?}"
                    );
                }
                previous_bottom = Some(bounds.bottom());
            }

            let start = sidebar_width(window).expect("侧栏可见");
            assert!(
                (start - SIDEBAR_WIDTH).abs() < 1.5,
                "一开始是 {SIDEBAR_WIDTH}：{start}"
            );

            // 抓住左栏右侧把手往右拖 78：栏宽跟着光标走。
            let y = window.viewport_size().height / 2.;
            window.drag(point(px(start - 2.), y), point(px(start + 78.), y), cx);
            window.render_frame(cx);
            let wider = sidebar_width(window).expect("侧栏仍可见");
            assert!(
                (wider - (start + 78.)).abs() < 2.,
                "侧栏跟着光标走：{wider}（本来 {start}）"
            );

            // Dock 收起再展开：整栏隐藏，回来还是拖出来的宽度。
            area.update(cx, |area, cx| {
                area.toggle_dock(DockPlacement::Left, window, cx)
            });
            window.render_frame(cx);
            assert!(!area.read(cx).is_dock_open(DockPlacement::Left));
            assert!(sidebar_width(window).is_none(), "收起后侧栏不再绘制");
            assert!(
                window.try_find("workbench-root").is_some(),
                "收起侧栏不影响中央页面"
            );

            area.update(cx, |area, cx| {
                area.toggle_dock(DockPlacement::Left, window, cx)
            });
            window.render_frame(cx);
            let reopened = sidebar_width(window).expect("侧栏重新展开");
            assert!(
                (reopened - wider).abs() < 1.5,
                "展开回来还是拖出来的宽度：{reopened} vs {wider}"
            );

            // 点导航里的「最小行动」：嵌入的最小行动工作区出现。
            let click_nav = |label: &str, window: &mut Window, cx: &mut App| {
                let item = window.within("app-sidebar-column").find_by_label(label);
                let bounds = item.bounds();
                let click = point(
                    bounds.origin.x + bounds.size.width / 2.,
                    bounds.origin.y + bounds.size.height / 2.,
                );
                window.pointer_down(click, MouseButton::Left, cx);
                window.pointer_up(click, MouseButton::Left, cx);
                window.render_frame(cx);
            };
            let click_inside =
                |scope: &'static str, label: &'static str, window: &mut Window, cx: &mut App| {
                    let item = window.within(scope).find_by_label(label);
                    let bounds = item.bounds();
                    let click = point(
                        bounds.origin.x + bounds.size.width / 2.,
                        bounds.origin.y + bounds.size.height / 2.,
                    );
                    window.pointer_down(click, MouseButton::Left, cx);
                    window.pointer_up(click, MouseButton::Left, cx);
                    window.render_frame(cx);
                };
            click_nav("最小行动", window, cx);
            assert!(
                window.try_find("min-action-root").is_some(),
                "切到最小行动后工作区出现"
            );
            assert!(
                window.try_find("workbench-root").is_none(),
                "切到最小行动后钉钉工作台不再显示"
            );

            // 点导航里的「开发工具」：进入工具箱首页，打开 JSON 工具后可返回目录。
            click_nav("开发工具", window, cx);
            assert!(
                window.try_find("toolbox-root").is_some(),
                "切到开发工具后工具箱出现"
            );
            assert!(
                window.try_find("toolbox-home").is_some(),
                "默认显示工具目录"
            );
            assert!(
                window.try_find("min-action-root").is_none(),
                "切到开发工具后最小行动不再显示"
            );
            click_inside("toolbox-root", "JSON 格式化", window, cx);
            assert!(
                window.try_find("toolbox-json-page").is_some(),
                "点工具卡片后打开 JSON 工具"
            );
            click_inside("toolbox-root", "工具列表", window, cx);
            assert!(window.try_find("toolbox-home").is_some(), "返回工具目录");

            // 点导航里的「组件示例」：进入组件目录，点卡片页内查看示例，再返回目录。
            click_nav("组件示例", window, cx);
            assert!(
                window.try_find("component-gallery-root").is_some(),
                "切到组件示例后组件目录出现"
            );
            assert!(
                window.try_find("gallery-home").is_some(),
                "默认显示组件目录"
            );
            assert!(
                window.try_find("toolbox-root").is_none(),
                "切到组件示例后开发工具不再显示"
            );
            window.click("open-example-button", cx);
            window.render_frame(cx);
            assert!(
                window.try_find("gallery-example").is_some(),
                "点组件卡片后页内显示示例"
            );
            window.click("gallery-back", cx);
            window.render_frame(cx);
            assert!(
                window.try_find("gallery-home").is_some(),
                "从示例返回组件目录"
            );

            // 点导航里的「GitHub」：中央切到合并后的 GitHub 页签，默认显示仓库子页。
            click_nav("GitHub", window, cx);
            assert!(
                window.try_find("repo-list-column").is_some(),
                "切到 GitHub 后默认显示仓库子页"
            );
            assert!(
                window.try_find("github-workspace").is_some(),
                "仓库收在 GitHub 页签里"
            );
            assert!(
                window
                    .within("github-workspace")
                    .find_by_label("仓库")
                    .selected()
                    == Some(true),
                "页内默认选中仓库子页签"
            );
            assert!(
                window
                    .within("app-sidebar-column")
                    .find_by_label("GitHub")
                    .selected()
                    == Some(true),
                "侧栏高亮 GitHub"
            );

            // 点页内「分类」子页签：仍是同一个 GitHub 页签，内容切到分类，侧栏仍高亮 GitHub。
            click_inside("github-workspace", "分类", window, cx);
            window.render_frame(cx);
            assert!(
                window.try_find("repo-list-column").is_none(),
                "切到分类后仓库子页不再显示"
            );
            assert!(window.try_find("category-scroll").is_some(), "分类子页出现");
            let active_ix = {
                let area = area.read(cx);
                let tree = area.layout(DockPlacement::Center).expect("中央工作区存在");
                let mut found = None;
                tree.root().walk(&mut |node| {
                    if let PaneRef::Tabs { active_ix, .. } = node.kind() {
                        found = Some(active_ix);
                    }
                });
                found
            };
            assert_eq!(active_ix, Some(4), "中央标签仍是 GitHub");
            assert!(
                window
                    .within("app-sidebar-column")
                    .find_by_label("GitHub")
                    .selected()
                    == Some(true),
                "页内切到分类后侧栏仍高亮 GitHub"
            );

            // 「编辑」菜单：切到标签子页并把焦点放进添加输入框。
            click_inside("github-workspace", "编辑 ▾", window, cx);
            assert!(
                window.try_find("github-edit-menu").is_some(),
                "编辑菜单展开"
            );
            {
                let item = window.find_by_label("添加标签");
                let bounds = item.bounds();
                let click = point(
                    bounds.origin.x + bounds.size.width / 2.,
                    bounds.origin.y + bounds.size.height / 2.,
                );
                window.pointer_down(click, MouseButton::Left, cx);
                window.pointer_up(click, MouseButton::Left, cx);
                window.render_frame(cx);
            }
            assert!(
                window.try_find("github-edit-menu").is_none(),
                "点完菜单项后收起"
            );
            assert!(
                window.try_find("tag-scroll").is_some(),
                "菜单项切到标签子页"
            );

            // 页内点「发现」子页签：仍落在 GitHub 页签里，侧栏始终高亮 GitHub。
            click_inside("github-workspace", "发现", window, cx);
            assert!(
                window.try_find("sources-scroll").is_some(),
                "页内点发现后切到发现子页"
            );
            assert!(
                window
                    .within("github-workspace")
                    .find_by_label("发现")
                    .selected()
                    == Some(true),
                "页内发现子页签同步高亮"
            );
            assert!(
                window
                    .within("app-sidebar-column")
                    .find_by_label("GitHub")
                    .selected()
                    == Some(true),
                "切到发现子页后侧栏仍高亮 GitHub"
            );

            // 点导航里的「S3 存储」：打开对象浏览页（测试里未初始化管理器时给出错误态）。
            click_nav("S3 存储", window, cx);
            assert!(
                window.try_find("s3-browser-root").is_some(),
                "切到 S3 存储后对象浏览页出现"
            );
            assert!(
                window
                    .within("app-sidebar-column")
                    .find_by_label("S3 存储")
                    .selected()
                    == Some(true),
                "侧栏高亮 S3 存储"
            );

            // 一路拖到比 Dock 最小宽度还窄：停在 Dock 的最小宽度，不把侧栏拖没。
            // （收起与展开走标签栏上的停靠开关；Dock 的侧栏最小宽度是 100px。）
            let now = sidebar_width(window).expect("侧栏仍可见");
            window.drag(point(px(now - 2.), y), point(px(10.), y), cx);
            window.render_frame(cx);
            let squeezed = sidebar_width(window).expect("侧栏仍可见");
            assert!(
                (squeezed - 100.).abs() < 1.5,
                "拖到再窄也该停在 Dock 的最小宽度：{squeezed}"
            );
            assert!(area.read(cx).is_dock_open(DockPlacement::Left));
        })
        .unwrap();
    }

    /// 命令面板：从侧栏按钮或快捷键打开，过滤后回车即可打开示例（新窗口）、
    /// Toy 工具（新窗口）和 GitHub 仓库（浏览器）。
    #[gpui_kit::test]
    async fn command_palette_opens_examples_tools_and_repositories(cx: &mut TestAppContext) {
        let (main_window, _shell) = open_shell(cx, "command-palette", true);

        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            window.click("open-command-palette", cx);
            window.render_frame(cx);
            assert!(
                window.find_by_label("搜索命令").visible(),
                "侧栏按钮应打开命令面板并把焦点交给搜索框"
            );
            assert_eq!(
                window.find_by_label("搜索命令").focused(),
                Some(true),
                "首次打开命令面板时搜索框应获得焦点"
            );

            window.input("Accordion", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();

        let windows = cx.windows();
        assert_eq!(windows.len(), 2, "选择组件示例应打开一个独立窗口");
        let example_window = windows
            .into_iter()
            .find(|window| *window != main_window)
            .expect("找到组件示例窗口");
        cx.update_window(example_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("example-root").is_some(),
                "新窗口显示所选组件示例"
            );
        })
        .unwrap();

        cx.update_window(main_window, |_, window, cx| {
            window.press("secondary-shift-p", cx);
            window.render_frame(cx);
            assert_eq!(
                window.find_by_label("搜索命令").focused(),
                Some(true),
                "再次打开命令面板时搜索框也应获得焦点"
            );
            window.input("JSON", cx);
            assert_eq!(
                window.find_by_label("搜索命令").value(),
                Some("JSON"),
                "输入应进入命令面板搜索框"
            );
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();

        let windows = cx.windows();
        assert_eq!(windows.len(), 3, "选择 Toy 工具应再打开一个独立窗口");
        let tool_window = windows
            .into_iter()
            .find(|window| *window != main_window && *window != example_window)
            .expect("找到 Toy 工具窗口");
        cx.update_window(tool_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("toolbox-json-page").is_some(),
                "新窗口显示所选的 JSON 工具"
            );
        })
        .unwrap();

        cx.update_window(main_window, |_, window, cx| {
            window.press("secondary-shift-p", cx);
            window.render_frame(cx);
            window.input("alpha", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();

        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/owner/alpha"),
            "选择 GitHub 仓库应交给浏览器打开"
        );
        assert_eq!(cx.windows().len(), 3, "打开 GitHub 仓库不应再创建应用窗口");
    }

    /// 快捷键设置：录制新组合键后立即生效；冲突与非法按键留在录制框里提示，
    /// Esc 取消、恢复默认后旧快捷键重新可用。
    #[gpui_kit::test]
    fn shortcuts_can_be_recorded_validated_reset_and_trigger_commands(cx: &mut TestAppContext) {
        let (main_window, _shell) = open_shell(cx, "shortcuts", false);

        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            window.press("alt-6", cx);
            window.render_frame(cx);
            assert!(
                window.try_find("settings-root").is_some(),
                "默认的 Alt+6 应切到设置页"
            );

            // 快捷键面板在「快捷键」分组里，先切过去再录制。
            window.within("settings-tabs").click(1usize, cx);
            window.render_frame(cx);

            window.click("shortcut-open_command_palette", cx);
            window.render_frame(cx);
            assert!(
                window.try_find("shortcut-recorder").is_some(),
                "点快捷键按钮后出现录制对话框"
            );

            window.press("ctrl-alt-k", cx);
            window.render_frame(cx);
            assert!(
                window.try_find("shortcut-recorder").is_none(),
                "录到合法组合键后对话框关闭"
            );
            assert_eq!(
                crate::shortcuts::binding(cx, crate::shortcuts::ShortcutId::OpenCommandPalette)
                    .expect("新快捷键已保存")
                    .canonical(),
                "secondary-alt-k"
            );

            window.press("secondary-alt-k", cx);
            window.render_frame(cx);
            assert!(
                window.find_by_label("搜索命令").visible(),
                "新快捷键应立即打开命令面板"
            );
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(
                window.try_find_by_label("搜索命令").is_none(),
                "Esc 关闭命令面板"
            );

            window.click("shortcut-open_command_palette", cx);
            window.render_frame(cx);
            window.press("alt-1", cx);
            window.render_frame(cx);
            assert!(
                window.try_find("shortcut-recorder").is_some(),
                "冲突的快捷键不会关闭录制对话框"
            );
            assert!(
                window.try_find("shortcut-recorder-error").is_some(),
                "冲突原因显示在录制框里"
            );

            window.press("a", cx);
            window.render_frame(cx);
            assert!(
                window.try_find("shortcut-recorder-error").is_some(),
                "没有修饰键的普通按键应被拒绝"
            );

            window.press("escape", cx);
            window.render_frame(cx);
            assert!(
                window.try_find("shortcut-recorder").is_none(),
                "Esc 取消录制"
            );
            assert_eq!(
                crate::shortcuts::binding(cx, crate::shortcuts::ShortcutId::OpenCommandPalette)
                    .expect("取消后保留原快捷键")
                    .canonical(),
                "secondary-alt-k"
            );

            window.click("reset-shortcut-open_command_palette", cx);
            window.render_frame(cx);
            assert_eq!(
                crate::shortcuts::binding(cx, crate::shortcuts::ShortcutId::OpenCommandPalette)
                    .expect("恢复默认快捷键")
                    .canonical(),
                "secondary-shift-p"
            );

            window.press("secondary-shift-p", cx);
            window.render_frame(cx);
            assert!(
                window.find_by_label("搜索命令").visible(),
                "恢复默认后旧快捷键重新可用"
            );

            window.press("escape", cx);
            window.render_frame(cx);
            window.press("alt-2", cx);
            window.render_frame(cx);
            assert!(
                window.try_find("min-action-root").is_some(),
                "关闭命令面板后全局页面快捷键仍应可用"
            );
        })
        .unwrap();
    }

    /// 设置页顶部用 Tabs 把配置分成「外观 / 快捷键 / 自动发现 / 存储」四组，
    /// 点击与键盘切换都只显示当前分组的面板。
    #[gpui_kit::test]
    fn settings_tabs_group_configuration_panels(cx: &mut TestAppContext) {
        let (main_window, _shell) = open_shell(cx, "settings-tabs", false);

        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            window.press("alt-6", cx);
            window.render_frame(cx);
            assert!(window.try_find("settings-root").is_some(), "应打开设置页");

            // 默认选中「外观」：只渲染外观面板。
            assert_eq!(
                window.find_by_label("外观").selected(),
                Some(true),
                "默认选中外观页签"
            );
            assert!(window.try_find("theme-system").is_some(), "外观面板可见");
            assert!(
                window.try_find("shortcut-open_command_palette").is_none(),
                "快捷键面板不应同时显示"
            );
            assert!(window.try_find("auto-discover").is_none());
            assert!(window.try_find("s3-test").is_none());

            // 点击「快捷键」页签：只显示快捷键面板。
            window.within("settings-tabs").click(1usize, cx);
            window.render_frame(cx);
            assert_eq!(
                window.find_by_label("快捷键").selected(),
                Some(true),
                "点击后选中快捷键页签"
            );
            assert!(
                window.try_find("shortcut-open_command_palette").is_some(),
                "快捷键面板可见"
            );
            assert!(window.try_find("theme-system").is_none());

            // 键盘路径：右方向键移动焦点，Enter 激活「自动发现」页签。
            window.press("right", cx);
            window.press("enter", cx);
            window.render_frame(cx);
            assert_eq!(
                window.find_by_label("自动发现").selected(),
                Some(true),
                "方向键 + Enter 可切到自动发现页签"
            );
            assert!(window.try_find("auto-discover").is_some());
            assert!(window.try_find("apply-interval").is_some());
            assert!(window.try_find("apply-batch").is_some());
            assert!(window.try_find("apply-token").is_some());
            assert!(
                window.try_find("shortcut-open_command_palette").is_none(),
                "切走之后旧分组不再显示"
            );

            // 点击「存储」页签：S3 与数据位置在同一组。
            window.within("settings-tabs").click(3usize, cx);
            window.render_frame(cx);
            assert_eq!(
                window.find_by_label("存储").selected(),
                Some(true),
                "点击后选中存储页签"
            );
            assert!(window.try_find("s3-test").is_some());
            assert!(window.try_find("s3-enable").is_some());
            assert!(window.try_find("choose-data-dir").is_some());
            assert!(window.try_find("auto-discover").is_none());
        })
        .unwrap();
    }

    /// 设置页展示 S3 存储配置入口（默认内嵌、可切换远程）。
    #[gpui_kit::test]
    fn settings_expose_s3_storage_controls(cx: &mut TestAppContext) {
        let (main_window, _shell) = open_shell(cx, "s3-settings", false);

        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            window.press("alt-6", cx);
            window.render_frame(cx);
            assert!(window.try_find("settings-root").is_some(), "应打开设置页");

            // S3 与数据位置归在「存储」分组里。
            window.within("settings-tabs").click(3usize, cx);
            window.render_frame(cx);

            assert!(
                window.try_find("s3-test").is_some(),
                "应显示 S3 连接测试按钮"
            );
            assert!(
                window.try_find("s3-enable").is_some(),
                "应显示启用远程 S3 按钮"
            );

            window.press("alt-7", cx);
            window.render_frame(cx);
            assert!(
                window.try_find("s3-browser-root").is_some(),
                "默认的 Alt+7 应切到 S3 存储页"
            );
        })
        .unwrap();
    }

    /// 窗口最下方应有全宽状态栏，主题切换也收在这里；默认内嵌模式不显示 S3 同步按钮。
    #[gpui_kit::test]
    fn status_bar_sits_at_the_bottom_of_the_window(cx: &mut TestAppContext) {
        let (main_window, _shell) = open_shell(cx, "status-bar", false);

        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            let bar = window.find("app-status-bar");
            let bounds = bar.bounds();
            let viewport = window.viewport_size();
            assert!(
                (bounds.bottom() - viewport.height).abs() <= px(1.5),
                "状态栏应贴住窗口最下边：bar={bounds:?}, viewport={viewport:?}"
            );
            assert!(
                window.try_find("theme-toggle").is_some(),
                "主题切换按钮应位于状态栏"
            );
            assert!(
                window.try_find("s3-sync-status").is_none(),
                "默认内嵌模式尚未执行切换时不显示同步按钮"
            );
        })
        .unwrap();
    }

    /// 启用远程 / 切回内嵌开始后，状态栏出现同步按钮；点击展开同步明细，Esc 关闭。
    #[gpui_kit::test]
    fn status_bar_shows_s3_sync_details_after_an_operation(cx: &mut TestAppContext) {
        let (main_window, shell) = open_shell(cx, "s3-sync-bar", false);

        cx.update(|cx| {
            let s3_ui = shell.read(cx).s3_ui.clone();
            s3_ui.update(cx, |ui, cx| {
                ui.begin_operation("正在启用远程 S3…", cx);
            });
        });
        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("s3-sync-status").is_some(),
                "开始操作后状态栏应出现同步按钮"
            );
            window.click("s3-sync-status", cx);
            window.render_frame(cx);
            assert!(
                window.try_find("s3-sync-details").is_some(),
                "点击同步按钮应展开同步明细"
            );
            assert!(
                window.find_by_label("S3 同步明细").visible(),
                "浮层应显示同步明细标题"
            );
            assert!(
                window.find_by_label("当前操作：正在启用远程 S3…").visible(),
                "浮层应显示当前操作"
            );
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(
                window.try_find("s3-sync-details").is_none(),
                "Esc 关闭同步明细"
            );
        })
        .unwrap();

        cx.update(|cx| {
            let s3_ui = shell.read(cx).s3_ui.clone();
            s3_ui.update(cx, |ui, cx| ui.finish_operation(cx));
        });
        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("s3-sync-status").is_some(),
                "操作结束后同步按钮保留，供继续查看明细"
            );
        })
        .unwrap();
    }

    /// 点顶部「S3 存储」页签（不是侧栏入口）时也应立即刷新一次对象列表。
    #[gpui_kit::test]
    fn opening_the_s3_tab_refreshes_the_browser(cx: &mut TestAppContext) {
        let (main_window, shell) = open_shell(cx, "s3-tab-refresh", false);
        let mut before = 0;

        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            before = shell.read(cx).s3_browser.read(cx).reload_revision();
            // 中央页签栏固定 7 个页面，S3 存储排在第六个（索引 5）。
            let tab = window
                .find_all_by_role(Role::Tab)
                .get(5)
                .cloned()
                .expect("顶部页签栏应有「S3 存储」页签");
            let bounds = tab.bounds();
            let click = point(
                bounds.origin.x + bounds.size.width / 2.,
                bounds.origin.y + bounds.size.height / 2.,
            );
            window.pointer_down(click, MouseButton::Left, cx);
            window.pointer_up(click, MouseButton::Left, cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("s3-browser-root").is_some(),
                "点顶部页签后应切到 S3 存储页"
            );
            let after = shell.read(cx).s3_browser.read(cx).reload_revision();
            assert_eq!(after, before + 1, "打开 S3 存储页签时应立即刷新一次");
        })
        .unwrap();
    }
}
