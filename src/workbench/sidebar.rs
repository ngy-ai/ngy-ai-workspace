//! 左侧导航栏：`@我 / @所有人`（按群）与 `单聊`（按人）两个可同时展开的手风琴分区。

use std::sync::Arc;

use chrono::Local;
use gpui_kit::component::button::{Toggle, ToggleGroup, ToggleVariants as _};
use gpui_kit::component::list::{List, ListDelegate, ListItem, ListState};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, IndexPath, Sizable as _, Size as ComponentSize,
    StyledExt as _, avatar::Avatar, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::format;
use super::{DataState, Workbench};
use crate::dingtalk::{MentionGroup, SingleChat};

/// 列表行主体高度（列表项自身还有 `py_1` 的内边距）。
const ROW_HEIGHT_REMS: f32 = 3.25;
/// 列表行头像尺寸（像素）。
const AVATAR_PX: f32 = 36.;

/// 左侧列表的时间范围筛选。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum TimePeriod {
    /// 只显示当天的记录（默认）。
    #[default]
    Today,
    /// 最近 3 个自然日（含今天）。
    Last3Days,
    /// 不限制时间，显示全部。
    All,
}

impl TimePeriod {
    fn matches(self, timestamp_ms: i64, now: &chrono::DateTime<Local>) -> bool {
        match self {
            TimePeriod::Today => format::within_recent_days(timestamp_ms, now, 1),
            TimePeriod::Last3Days => format::within_recent_days(timestamp_ms, now, 3),
            TimePeriod::All => true,
        }
    }
}

/// 两个列表委托共有的能力：把「可见行号」映射回会话 cid。
pub(super) trait CidRows {
    fn cid_at(&self, row: usize) -> Option<String>;
}

/// `@我 / @所有人` 列表：每个群一行。
pub struct MentionGroupsDelegate {
    groups: Arc<Vec<MentionGroup>>,
    /// 过滤后的群下标（指向 `groups`），顺序与列表行一致。
    visible: Vec<usize>,
    query: String,
    period: TimePeriod,
    selected_index: Option<usize>,
}

impl MentionGroupsDelegate {
    pub fn new() -> Self {
        Self {
            groups: Arc::new(Vec::new()),
            visible: Vec::new(),
            query: String::new(),
            period: TimePeriod::Today,
            selected_index: None,
        }
    }

    pub fn set_groups(&mut self, groups: Arc<Vec<MentionGroup>>) {
        self.groups = groups;
        self.rebuild_visible();
    }

    pub fn set_period(&mut self, period: TimePeriod) {
        if self.period == period {
            return;
        }
        self.period = period;
        self.rebuild_visible();
    }

    fn rebuild_visible(&mut self) {
        let needle = self.query.trim().to_lowercase();
        let now = Local::now();
        self.visible = self
            .groups
            .iter()
            .enumerate()
            .filter(|(_, group)| {
                self.period.matches(group.latest_at, &now) && group_matches(group, &needle)
            })
            .map(|(index, _)| index)
            .collect();
    }

    fn group_at(&self, row: usize) -> Option<&MentionGroup> {
        self.visible
            .get(row)
            .and_then(|index| self.groups.get(*index))
    }

    pub fn index_of(&self, cid: &str) -> Option<usize> {
        self.visible
            .iter()
            .position(|index| self.groups.get(*index).is_some_and(|g| g.cid == cid))
    }

    fn empty_title(&self) -> &'static str {
        if !self.query.trim().is_empty() {
            "没有匹配的群聊"
        } else {
            match self.period {
                TimePeriod::Today => "今天还没有 @我 / @所有人 的消息",
                TimePeriod::Last3Days => "近 3 天没有 @我 / @所有人 的消息",
                TimePeriod::All => "还没有 @我 / @所有人 的消息",
            }
        }
    }

    fn empty_hint(&self) -> &'static str {
        if !self.query.trim().is_empty() {
            "换个关键词，或清空搜索框查看全部。"
        } else {
            match self.period {
                TimePeriod::Today | TimePeriod::Last3Days => {
                    "可以在上方切换到「近3天」或「更多」查看更早的消息。"
                }
                TimePeriod::All => "群里有人 @你 或 @所有人 时，会按群出现在这里。",
            }
        }
    }
}

impl CidRows for MentionGroupsDelegate {
    fn cid_at(&self, row: usize) -> Option<String> {
        self.group_at(row).map(|g| g.cid.clone())
    }
}

fn group_matches(group: &MentionGroup, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    group.title.to_lowercase().contains(needle)
        || group.preview.to_lowercase().contains(needle)
        || group.mentions.iter().any(|m| {
            m.sender_name.to_lowercase().contains(needle) || m.text.to_lowercase().contains(needle)
        })
}

impl ListDelegate for MentionGroupsDelegate {
    type Item = ListItem;

    fn perform_search(
        &mut self,
        query: &str,
        _window: &mut Window,
        _cx: &mut Context<ListState<Self>>,
    ) -> Task<()> {
        self.query = query.trim().to_string();
        self.rebuild_visible();
        self.selected_index = None;
        Task::ready(())
    }

    fn items_count(&self, _section: usize, _cx: &App) -> usize {
        self.visible.len()
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let group = self.group_at(ix.row)?;
        let row = mention_group_row(group, ix.row, cx);
        Some(ListItem::new(ix.row).child(row))
    }

    fn item_accessibility_label(&self, ix: IndexPath, _cx: &App) -> Option<SharedString> {
        let group = self.group_at(ix.row)?;
        Some(
            format!(
                "{}，{} 条 @我 / @所有人，{}",
                group.title,
                group.count(),
                group.preview
            )
            .into(),
        )
    }

    fn render_empty(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> impl IntoElement {
        list_empty_state(
            IconName::Inbox,
            self.empty_title(),
            self.empty_hint(),
            cx.theme().muted_foreground,
        )
    }

    fn set_selected_index(
        &mut self,
        ix: Option<IndexPath>,
        _window: &mut Window,
        _cx: &mut Context<ListState<Self>>,
    ) {
        self.selected_index = ix.map(|ix| ix.row);
    }
}

/// `单聊` 列表：每个联系人一行。
pub struct SingleChatsDelegate {
    chats: Arc<Vec<SingleChat>>,
    visible: Vec<usize>,
    query: String,
    period: TimePeriod,
    selected_index: Option<usize>,
}

impl SingleChatsDelegate {
    pub fn new() -> Self {
        Self {
            chats: Arc::new(Vec::new()),
            visible: Vec::new(),
            query: String::new(),
            period: TimePeriod::Today,
            selected_index: None,
        }
    }

    pub fn set_chats(&mut self, chats: Arc<Vec<SingleChat>>) {
        self.chats = chats;
        self.rebuild_visible();
    }

    pub fn set_period(&mut self, period: TimePeriod) {
        if self.period == period {
            return;
        }
        self.period = period;
        self.rebuild_visible();
    }

    fn rebuild_visible(&mut self) {
        let needle = self.query.trim().to_lowercase();
        let now = Local::now();
        self.visible = self
            .chats
            .iter()
            .enumerate()
            .filter(|(_, chat)| {
                self.period.matches(chat.last_activity, &now) && chat_matches(chat, &needle)
            })
            .map(|(index, _)| index)
            .collect();
    }

    fn chat_at(&self, row: usize) -> Option<&SingleChat> {
        self.visible
            .get(row)
            .and_then(|index| self.chats.get(*index))
    }

    pub fn index_of(&self, cid: &str) -> Option<usize> {
        self.visible
            .iter()
            .position(|index| self.chats.get(*index).is_some_and(|c| c.cid == cid))
    }

    fn empty_title(&self) -> &'static str {
        if !self.query.trim().is_empty() {
            "没有匹配的联系人"
        } else {
            match self.period {
                TimePeriod::Today => "今天还没有单聊消息",
                TimePeriod::Last3Days => "近 3 天没有单聊消息",
                TimePeriod::All => "还没有单聊消息",
            }
        }
    }

    fn empty_hint(&self) -> &'static str {
        if !self.query.trim().is_empty() {
            "换个关键词，或清空搜索框查看全部。"
        } else {
            match self.period {
                TimePeriod::Today | TimePeriod::Last3Days => {
                    "可以在上方切换到「近3天」或「更多」查看更早的消息。"
                }
                TimePeriod::All => "和同事的一对一聊天会按人出现在这里。",
            }
        }
    }
}

impl CidRows for SingleChatsDelegate {
    fn cid_at(&self, row: usize) -> Option<String> {
        self.chat_at(row).map(|c| c.cid.clone())
    }
}

fn chat_matches(chat: &SingleChat, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    chat.peer_name.to_lowercase().contains(needle)
        || chat.preview.to_lowercase().contains(needle)
        || chat.peer_uid.contains(needle)
}

impl ListDelegate for SingleChatsDelegate {
    type Item = ListItem;

    fn perform_search(
        &mut self,
        query: &str,
        _window: &mut Window,
        _cx: &mut Context<ListState<Self>>,
    ) -> Task<()> {
        self.query = query.trim().to_string();
        self.rebuild_visible();
        self.selected_index = None;
        Task::ready(())
    }

    fn items_count(&self, _section: usize, _cx: &App) -> usize {
        self.visible.len()
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let chat = self.chat_at(ix.row)?;
        let row = single_chat_row(chat, ix.row, cx);
        Some(ListItem::new(ix.row).child(row))
    }

    fn item_accessibility_label(&self, ix: IndexPath, _cx: &App) -> Option<SharedString> {
        let chat = self.chat_at(ix.row)?;
        let unread = if chat.unread > 0 {
            format!("，未读 {} 条", chat.unread)
        } else {
            String::new()
        };
        Some(format!("{}{unread}，{}", chat.peer_name, chat.preview).into())
    }

    fn render_empty(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> impl IntoElement {
        list_empty_state(
            IconName::User,
            self.empty_title(),
            self.empty_hint(),
            cx.theme().muted_foreground,
        )
    }

    fn set_selected_index(
        &mut self,
        ix: Option<IndexPath>,
        _window: &mut Window,
        _cx: &mut Context<ListState<Self>>,
    ) {
        self.selected_index = ix.map(|ix| ix.row);
    }
}

/// 列表行的右键菜单：唯一菜单项「在钉钉中打开」，点击后交给系统协议唤起钉钉。
fn dingtalk_context_menu(
    url: String,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    move |menu, _, _| {
        let url = url.clone();
        menu.item(
            PopupMenuItem::new("在钉钉中打开")
                .icon(IconName::ExternalLink)
                .on_click(move |_, _, cx| cx.open_url(&url)),
        )
    }
}

fn mention_group_row(group: &MentionGroup, row_ix: usize, cx: &App) -> impl IntoElement {
    let now = Local::now();
    let muted = cx.theme().muted_foreground;
    let url = crate::dingtalk::group_chat_url(&group.cid);
    let row = h_flex()
        .id(SharedString::from(format!("mention-group-row-{row_ix}")))
        .context_menu(dingtalk_context_menu(url))
        .w_full()
        .items_center()
        .gap_3()
        .h(rems(ROW_HEIGHT_REMS))
        .min_w_0()
        .child(
            Avatar::new()
                .name(group.title.clone())
                .with_size(px(AVATAR_PX)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(rems(0.0625))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_sm()
                                .font_medium()
                                .text_color(cx.theme().foreground)
                                .child(group.title.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(muted)
                                .child(format::short_time(group.latest_at, &now)),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(muted)
                                .child(group.preview.clone()),
                        )
                        .child(count_pill(group.count(), cx)),
                ),
        );
    row
}

fn single_chat_row(chat: &SingleChat, row_ix: usize, cx: &App) -> impl IntoElement {
    let now = Local::now();
    let muted = cx.theme().muted_foreground;
    let url = crate::dingtalk::single_chat_url(&chat.peer_uid);
    let row = h_flex()
        .id(SharedString::from(format!("single-chat-row-{row_ix}")))
        .context_menu(dingtalk_context_menu(url))
        .w_full()
        .items_center()
        .gap_3()
        .h(rems(ROW_HEIGHT_REMS))
        .min_w_0()
        .child(
            Avatar::new()
                .name(chat.peer_name.clone())
                .with_size(px(AVATAR_PX)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(rems(0.0625))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_sm()
                                .font_medium()
                                .text_color(cx.theme().foreground)
                                .child(chat.peer_name.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(muted)
                                .child(format::short_time(chat.last_activity, &now)),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(muted)
                                .child(chat.preview.clone()),
                        )
                        .when(chat.unread > 0, |el| {
                            el.child(count_pill(chat.unread as usize, cx))
                        }),
                ),
        );
    row
}

/// 未读数 / 提及条数的小胶囊（内联元素，非浮层角标）。
pub(super) fn count_pill(count: usize, cx: &App) -> impl IntoElement {
    let label = if count > 99 {
        "99+".to_string()
    } else {
        count.to_string()
    };
    div()
        .flex_none()
        .h(rems(1.25))
        .min_w(rems(1.25))
        .px(rems(0.375))
        .rounded_full()
        .bg(cx.theme().danger)
        .text_color(cx.theme().danger_foreground)
        .text_xs()
        .font_medium()
        .line_height(relative(1.0))
        .flex()
        .items_center()
        .justify_center()
        .child(label)
}

fn list_empty_state(
    icon: IconName,
    title: &'static str,
    hint: &'static str,
    muted: Hsla,
) -> impl IntoElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_2()
        .px_6()
        .text_center()
        .child(
            Icon::new(icon)
                .with_size(ComponentSize::Large)
                .text_color(muted.opacity(0.55)),
        )
        .child(
            div()
                .text_sm()
                .font_medium()
                .text_color(muted.opacity(1.0))
                .child(title),
        )
        .child(div().text_xs().text_color(muted.opacity(0.8)).child(hint))
}

fn section_title(label: &'static str, count: Option<usize>, muted: Hsla) -> impl IntoElement {
    let count_label = match count {
        Some(count) => count.to_string(),
        None => "–".to_string(),
    };
    h_flex()
        .w_full()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_sm()
                .font_medium()
                .child(label),
        )
        .child(
            div()
                .flex_none()
                .text_xs()
                .text_color(muted)
                .child(count_label),
        )
}

/// 时间范围切换：当日 / 近3天 / 更多（用分段 ToggleGroup，不使用 Tab）。
fn period_switch(
    id: &'static str,
    selected: TimePeriod,
    on_select: impl Fn(&TimePeriod, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let toggle = |key: &str, label: &'static str, period: TimePeriod| {
        Toggle::new(SharedString::from(format!("{id}-{key}")))
            .flex_1()
            .label(label)
            .checked(selected == period)
    };

    ToggleGroup::new(id)
        .segmented()
        .single()
        .small()
        .outline()
        .w_full()
        .accessibility_label("时间范围")
        .child(toggle("today", "当日", TimePeriod::Today))
        .child(toggle("3d", "近3天", TimePeriod::Last3Days))
        .child(toggle("all", "更多", TimePeriod::All))
        .on_click(move |checks: &Vec<bool>, window, cx| {
            let period = match checks.iter().position(|checked| *checked) {
                Some(0) => TimePeriod::Today,
                Some(1) => TimePeriod::Last3Days,
                Some(2) => TimePeriod::All,
                // 再次点击当前项会取消勾选，此时保持原选择不变。
                _ => return,
            };
            on_select(&period, window, cx);
        })
        .into_any_element()
}

/// 可折叠分区标题：点击展开 / 收起，样式对齐 Accordion 的 small 标题行。
fn sidebar_header(
    section_ix: usize,
    open: bool,
    label: &'static str,
    title: impl IntoElement,
    focus_handle: FocusHandle,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    foreground: Hsla,
    muted: Hsla,
) -> AnyElement {
    h_flex()
        .id(("workbench-section-header", section_ix))
        .test_support()
        .track_focus(&focus_handle.clone().tab_index(0).tab_stop(true))
        .role(Role::Button)
        .aria_label(label)
        .aria_expanded(open)
        .w_full()
        .flex_none()
        .justify_between()
        .gap_3()
        .font_medium()
        .py_1p5()
        .px_2()
        .cursor_pointer()
        .when(open, |el| el.text_color(foreground))
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap_1()
                .child(title),
        )
        .child(
            Icon::new(IconName::ChevronDown)
                .xsmall()
                .flex_none()
                .text_color(muted)
                .rotate(percentage(if open { 0.5 } else { 0.0 })),
        )
        .on_click(on_toggle)
        .into_any_element()
}

/// 左侧一个可折叠分区：展开时用 `flex_1` 占满可用高度，关闭时只保留标题行。
fn sidebar_section(
    section_ix: usize,
    open: bool,
    last: bool,
    header: AnyElement,
    content: AnyElement,
    border: Hsla,
    card_bg: Hsla,
) -> AnyElement {
    v_flex()
        .id(("workbench-section", section_ix))
        .test_support()
        .w_full()
        .min_h_0()
        .when(open, |el| el.flex_1())
        .when(!open, |el| el.flex_none())
        .when(!last, |el| el.border_b_1().border_color(border))
        .bg(card_bg)
        .child(header)
        .when(open, |el| el.child(content))
        .into_any_element()
}

impl Workbench {
    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let sidebar_bg = theme.sidebar;
        let sidebar_fg = theme.sidebar_foreground;
        let sidebar_border = theme.sidebar_border;
        let muted = theme.muted_foreground;
        let border = theme.border;
        let foreground = theme.foreground;
        let card_bg: Hsla = theme.tokens.accordion.into();
        let radius_lg = theme.radius_lg;

        let root = |body: AnyElement| {
            v_flex()
                .id("workbench-sidebar")
                .test_support()
                .w(rems(21.))
                .h_full()
                .flex_none()
                .min_h_0()
                .overflow_hidden()
                .bg(sidebar_bg)
                .text_color(sidebar_fg)
                .border_r_1()
                .border_color(sidebar_border)
                .child(body)
                .into_any_element()
        };

        let DataState::Ready(data) = &self.data else {
            let body: AnyElement = match &self.data {
                DataState::Loading => v_flex()
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .px_6()
                    .child(Icon::new(IconName::LoaderCircle).text_color(muted))
                    .child(div().text_xs().text_color(muted).child("正在连接本机钉钉…"))
                    .into_any_element(),
                DataState::Failed(_) => v_flex()
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .px_6()
                    .text_center()
                    .child(
                        Icon::new(IconName::CircleAlert)
                            .with_size(ComponentSize::Large)
                            .text_color(muted.opacity(0.55)),
                    )
                    .child(div().text_sm().font_medium().child("尚未读取到钉钉数据"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child("请查看右侧的失败原因，处理后点击重试。"),
                    )
                    .into_any_element(),
                DataState::Ready(_) => unreachable!(),
            };
            return root(body);
        };

        let mentions_count = Some(data.total_mentions());
        let chats_count = Some(data.single_chats.len());

        let mention_switch = period_switch(
            "mention-period",
            self.mention_period,
            cx.listener(|this: &mut Workbench, period: &TimePeriod, window, cx| {
                this.set_mention_period(*period, window, cx);
            }),
        );
        let chat_switch = period_switch(
            "chat-period",
            self.chat_period,
            cx.listener(|this: &mut Workbench, period: &TimePeriod, window, cx| {
                this.set_chat_period(*period, window, cx);
            }),
        );

        let mention_header = sidebar_header(
            0,
            self.mention_open,
            "@我 / @所有人",
            section_title("@我 / @所有人", mentions_count, muted),
            self.mention_header_focus.clone(),
            cx.listener(|this: &mut Workbench, _: &ClickEvent, _window, cx| {
                this.mention_open = !this.mention_open;
                cx.notify();
            }),
            foreground,
            muted,
        );
        let mention_content = v_flex()
            .w_full()
            .flex_1()
            .min_h_0()
            .px_2()
            .pb_1p5()
            .gap_1p5()
            .child(div().w_full().flex_none().child(mention_switch))
            .child(
                div()
                    .id(("workbench-section-list", 0usize))
                    .test_support()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .child(
                        List::new(&self.groups_list)
                            .size_full()
                            .search_placeholder("搜索群名或 @我 / @所有人 消息"),
                    ),
            )
            .into_any_element();
        let mention_section = sidebar_section(
            0,
            self.mention_open,
            false,
            mention_header,
            mention_content,
            border,
            card_bg,
        );

        let chat_header = sidebar_header(
            1,
            self.chat_open,
            "单聊",
            section_title("单聊", chats_count, muted),
            self.chat_header_focus.clone(),
            cx.listener(|this: &mut Workbench, _: &ClickEvent, _window, cx| {
                this.chat_open = !this.chat_open;
                cx.notify();
            }),
            foreground,
            muted,
        );
        let chat_content = v_flex()
            .w_full()
            .flex_1()
            .min_h_0()
            .px_2()
            .pb_1p5()
            .gap_1p5()
            .child(div().w_full().flex_none().child(chat_switch))
            .child(
                div()
                    .id(("workbench-section-list", 1usize))
                    .test_support()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .child(
                        List::new(&self.chats_list)
                            .size_full()
                            .search_placeholder("搜索联系人或消息内容"),
                    ),
            )
            .into_any_element();
        let chat_section = sidebar_section(
            1,
            self.chat_open,
            true,
            chat_header,
            chat_content,
            border,
            card_bg,
        );

        let card = v_flex()
            .id("workbench-sections")
            .test_support()
            .w_full()
            .flex_1()
            .min_h_0()
            .border_1()
            .border_color(border)
            .rounded(radius_lg)
            .overflow_hidden()
            .bg(card_bg)
            .text_sm()
            .child(mention_section)
            .child(chat_section);

        let body = v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .px_2()
            .py_2()
            .child(card)
            .into_any_element();
        root(body)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{Duration, Local};

    use super::{
        CidRows, MentionGroup, MentionGroupsDelegate, SingleChat, SingleChatsDelegate, TimePeriod,
    };

    fn minutes_ago(minutes: i64) -> i64 {
        (Local::now() - Duration::minutes(minutes)).timestamp_millis()
    }

    fn mention_group(cid: &str, latest_at: i64) -> MentionGroup {
        MentionGroup {
            cid: cid.to_string(),
            title: cid.to_string(),
            preview: String::new(),
            latest_at,
            mentions: Vec::new(),
        }
    }

    fn single_chat(cid: &str, last_activity: i64) -> SingleChat {
        SingleChat {
            cid: cid.to_string(),
            peer_uid: cid.to_string(),
            peer_name: cid.to_string(),
            unread: 0,
            last_activity,
            preview: String::new(),
        }
    }

    #[test]
    fn mention_delegate_filters_by_time_period() {
        let mut delegate = MentionGroupsDelegate::new();
        delegate.set_groups(Arc::new(vec![
            mention_group("recent", minutes_ago(5)),
            mention_group("two-days", minutes_ago(60 * 24 * 2)),
            mention_group("old", minutes_ago(60 * 24 * 10)),
        ]));

        // 默认只显示当日。
        assert_eq!(delegate.cid_at(0).as_deref(), Some("recent"));
        assert_eq!(delegate.cid_at(1), None);

        delegate.set_period(TimePeriod::Last3Days);
        assert_eq!(delegate.cid_at(1).as_deref(), Some("two-days"));
        assert_eq!(delegate.cid_at(2), None);

        delegate.set_period(TimePeriod::All);
        assert_eq!(delegate.cid_at(2).as_deref(), Some("old"));
    }

    #[test]
    fn chat_delegate_filters_by_time_period() {
        let mut delegate = SingleChatsDelegate::new();
        delegate.set_chats(Arc::new(vec![
            single_chat("recent", minutes_ago(5)),
            single_chat("two-days", minutes_ago(60 * 24 * 2)),
            single_chat("old", minutes_ago(60 * 24 * 10)),
        ]));

        assert_eq!(delegate.cid_at(0).as_deref(), Some("recent"));
        assert_eq!(delegate.cid_at(1), None);

        delegate.set_period(TimePeriod::Last3Days);
        assert_eq!(delegate.cid_at(1).as_deref(), Some("two-days"));
        assert_eq!(delegate.cid_at(2), None);

        delegate.set_period(TimePeriod::All);
        assert_eq!(delegate.cid_at(2).as_deref(), Some("old"));
    }
}
