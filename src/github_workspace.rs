//! GitHub 工作区：把仓库、分类、标签、发现四个子页收进同一个 Dock 页签。
//!
//! 页签本身由外层 Dock 管理；这里负责页内的顶部工具栏（「编辑」菜单 + 四个子页签）
//! 和当前子页的切换。四个子视图各自持有数据与交互状态，切换子页不会重建它们。

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, ThemeStyled as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    popover::Popover,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::discovery::SourcesView;
use crate::discovery::runner::DiscoveryRunner;
use crate::library::Library;
use crate::repos::ReposView;
use crate::taxonomy::{TaxonomyKind, TaxonomyView};

/// GitHub 工作区里的四个子页。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GithubTab {
    /// 仓库：列表 + 详情。
    Repos,
    /// 分类：分类树管理。
    Categories,
    /// 标签：标签管理。
    Tags,
    /// 发现：发现地址与运行状态。
    Discovery,
}

impl GithubTab {
    /// 固定顺序，与工具栏和侧栏一致。
    pub const ALL: [GithubTab; 4] = [Self::Repos, Self::Categories, Self::Tags, Self::Discovery];

    /// 页签与侧栏显示的名字。
    pub fn label(self) -> &'static str {
        match self {
            Self::Repos => "仓库",
            Self::Categories => "分类",
            Self::Tags => "标签",
            Self::Discovery => "发现",
        }
    }

    /// 侧栏导航用的图标；页内工具栏只显示文字。
    pub fn icon(self) -> IconName {
        match self {
            Self::Repos => IconName::Library,
            Self::Categories => IconName::FolderTree,
            Self::Tags => IconName::Tag,
            Self::Discovery => IconName::Radar,
        }
    }

    /// 稳定的元素 id 后缀，不随界面文案变化。
    fn key(self) -> &'static str {
        match self {
            Self::Repos => "repos",
            Self::Categories => "categories",
            Self::Tags => "tags",
            Self::Discovery => "discovery",
        }
    }
}

/// 「编辑」菜单里的一项。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditAction {
    Repo,
    Category,
    Tag,
    Source,
}

impl EditAction {
    fn label(self) -> &'static str {
        match self {
            Self::Repo => "添加仓库",
            Self::Category => "添加分类",
            Self::Tag => "添加标签",
            Self::Source => "添加发现地址",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Repo => "add-repo",
            Self::Category => "add-category",
            Self::Tag => "add-tag",
            Self::Source => "add-source",
        }
    }
}

/// 合并后的 GitHub 页面：一个顶部工具栏 + 当前子视图。
pub struct GithubWorkspace {
    repos: Entity<ReposView>,
    categories: Entity<TaxonomyView>,
    tags: Entity<TaxonomyView>,
    sources: Entity<SourcesView>,
    tab: GithubTab,
    edit_menu_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl GithubWorkspace {
    pub fn new(
        library: Entity<Library>,
        runner: Entity<DiscoveryRunner>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let repos = cx.new(|cx| ReposView::new(library.clone(), runner.clone(), window, cx));
        let categories =
            cx.new(|cx| TaxonomyView::new(library.clone(), TaxonomyKind::Category, window, cx));
        let tags = cx.new(|cx| TaxonomyView::new(library.clone(), TaxonomyKind::Tag, window, cx));
        let sources = cx.new(|cx| SourcesView::new(library, runner, window, cx));
        let subscriptions = vec![
            // 主题切换时重绘工具栏与子页签。
            cx.observe_global::<gpui_kit::base::Theme>(|_, cx| cx.notify()),
        ];

        Self {
            repos,
            categories,
            tags,
            sources,
            tab: GithubTab::Repos,
            edit_menu_open: false,
            _subscriptions: subscriptions,
        }
    }

    /// 当前子页。
    pub fn tab(&self) -> GithubTab {
        self.tab
    }

    /// 切到指定子页，并收起可能展开的「编辑」菜单。
    pub fn select(&mut self, tab: GithubTab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.edit_menu_open = false;
        cx.notify();
    }

    fn set_edit_menu_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.edit_menu_open = open;
        cx.notify();
    }

    /// 执行「编辑」菜单里的动作：切到对应子页，再打开对话框或把焦点放进输入框。
    fn run_edit_action(&mut self, action: EditAction, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_menu_open = false;
        match action {
            EditAction::Repo => {
                self.tab = GithubTab::Repos;
                self.repos
                    .update(cx, |view, cx| view.open_add_dialog(window, cx));
            }
            EditAction::Category => {
                self.tab = GithubTab::Categories;
                self.categories
                    .update(cx, |view, cx| view.focus_add_input(window, cx));
            }
            EditAction::Tag => {
                self.tab = GithubTab::Tags;
                self.tags
                    .update(cx, |view, cx| view.focus_add_input(window, cx));
            }
            EditAction::Source => {
                self.tab = GithubTab::Discovery;
                self.sources
                    .update(cx, |view, cx| view.focus_add_input(window, cx));
            }
        }
        cx.notify();
    }

    /// 页内工具栏：与「最小行动」一致，左边是「编辑 ▾」菜单，右边是四个子页签。
    fn render_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let (toolbar_bg, border) = {
            let theme = cx.theme();
            (theme.title_bar, theme.border)
        };
        let open = self.edit_menu_open;
        let weak = cx.entity().downgrade();
        let weak_menu = weak.clone();
        let weak_items = weak.clone();

        let trigger = Button::new("github-edit-trigger")
            .ghost()
            .xsmall()
            // 与右侧子页签同高、同字号，保持「最小行动」工具栏的比例。
            .h_6()
            .px_3()
            .label("编辑 ▾")
            .aria_expanded(open);

        let menu = Popover::new("github-edit-popover")
            .trigger(trigger)
            .open(open)
            .on_open_change(move |open, _window, cx| {
                let open = *open;
                let _ = weak_menu.update(cx, |this, cx| this.set_edit_menu_open(open, cx));
            })
            .appearance(false)
            .content(move |_state, _window, cx| {
                let (hover, foreground, border) = {
                    let theme = cx.theme();
                    (theme.muted, theme.foreground, theme.border)
                };
                let weak_items = weak_items.clone();
                let item = move |action: EditAction| {
                    let weak = weak_items.clone();
                    div()
                        .id(SharedString::from(format!("github-edit-{}", action.key())))
                        .test_support()
                        .role(Role::MenuItem)
                        .aria_label(action.label())
                        .w_full()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .text_xs()
                        .text_color(foreground)
                        .hover(move |style| style.bg(hover))
                        .child(action.label())
                        .on_click(move |_, window, cx| {
                            let _ = weak
                                .update(cx, |this, cx| this.run_edit_action(action, window, cx));
                        })
                };

                v_flex()
                    .id("github-edit-menu")
                    .test_support()
                    .min_w_48()
                    .p_1()
                    .popover_style(cx)
                    .child(item(EditAction::Repo))
                    .child(item(EditAction::Category))
                    .child(item(EditAction::Tag))
                    .child(div().h(px(1.)).mx_1().my_1().bg(border))
                    .child(item(EditAction::Source))
            });

        h_flex()
            .id("github-toolbar")
            .test_support()
            .flex_none()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(border)
            .bg(toolbar_bg)
            .child(menu)
            // 1px 是分隔线本身，不是间距，按物理发丝线保留。
            .child(div().w(px(1.)).h_4().flex_shrink_0().bg(border))
            .children(
                GithubTab::ALL
                    .into_iter()
                    .map(|tab| self.tab_button(tab, cx)),
            )
            .into_any_element()
    }

    fn tab_button(&self, tab: GithubTab, cx: &mut Context<Self>) -> AnyElement {
        let (tab_active, tab_active_fg, secondary_fg, muted, foreground) = {
            let theme = cx.theme();
            (
                theme.tab_active,
                theme.tab_active_foreground,
                theme.secondary_foreground,
                theme.muted,
                theme.foreground,
            )
        };
        let active = self.tab == tab;
        let weak = cx.entity().downgrade();

        div()
            .id(SharedString::from(format!("github-tab-{}", tab.key())))
            .test_support()
            .role(Role::Tab)
            .aria_label(tab.label())
            .aria_selected(active)
            .px_3()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .text_xs()
            .when(active, |this| {
                this.bg(tab_active)
                    .text_color(tab_active_fg)
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .when(!active, |this| {
                this.text_color(secondary_fg)
                    .hover(move |style| style.bg(muted).text_color(foreground))
            })
            .child(tab.label())
            .on_click(move |_, _, cx| {
                let _ = weak.update(cx, |this, cx| this.select(tab, cx));
            })
            .into_any_element()
    }
}

impl Render for GithubWorkspace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (background, foreground) = {
            let theme = cx.theme();
            (theme.background, theme.foreground)
        };
        let toolbar = self.render_toolbar(cx);
        let content: AnyElement = match self.tab {
            GithubTab::Repos => self.repos.clone().into_any_element(),
            GithubTab::Categories => self.categories.clone().into_any_element(),
            GithubTab::Tags => self.tags.clone().into_any_element(),
            GithubTab::Discovery => self.sources.clone().into_any_element(),
        };

        v_flex()
            .id("github-workspace")
            .test_support()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(background)
            .text_color(foreground)
            .child(toolbar)
            .child(
                div()
                    .id("github-content")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .child(content),
            )
    }
}
