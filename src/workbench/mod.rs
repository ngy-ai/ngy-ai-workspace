//! 钉钉工作台主视图：左侧 `@我 / @所有人` / `单聊` 列表，右侧对应详情。
//!
//! 状态流转：
//! * 启动后在后台线程定位钉钉数据目录、解密本地库快照并读取数据；
//! * 读取完成后把 `@我 / @所有人` 按群、单聊按人填进两个 `ListState`；
//! * 选中某个单聊时，按 `crc32(cid) % 128` 直接读对应分表，取最近若干条消息。

mod detail;
mod format;
mod sidebar;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDate};
use gpui_kit::component::list::{ListEvent, ListState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, IndexPath, Sizable as _, StyledExt as _,
    button::Button, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::dingtalk::{self, ChatMessage, WorkbenchData};
use sidebar::{CidRows as _, MentionGroupsDelegate, SingleChatsDelegate, TimePeriod};

pub const APP_TITLE: &str = "钉钉工作台";

/// 自动刷新间隔。
pub const AUTO_REFRESH_INTERVAL: Duration = Duration::from_secs(60);
/// `@我 / @所有人` 详情一次渲染的消息条数，避免单群上万条消息一次性布局。
const MENTION_PAGE_SIZE: usize = 200;

/// 距离上次刷新尝试是否已达到自动刷新间隔。
fn is_refresh_due(last_attempt: Option<Instant>, now: Instant, interval: Duration) -> bool {
    match last_attempt {
        Some(last) => now.saturating_duration_since(last) >= interval,
        None => true,
    }
}

/// 滚动位置是否已接近底部（offset 为负值，底部时等于 -max_offset）。
fn scroll_offset_at_bottom(offset_y: Pixels, max_offset_y: Pixels) -> bool {
    max_offset_y <= px(0.) || offset_y <= -max_offset_y + px(2.)
}

actions!(
    workbench,
    [Refresh, FocusSearch, ShowMentions, ShowSingleChats]
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WorkbenchTab {
    /// 按群分组的 `@我 / @所有人` 消息。
    Mentions,
    /// 按人分组的单聊。
    SingleChats,
}

enum DataState {
    Loading,
    Ready(Arc<WorkbenchData>),
    Failed(String),
}

enum ChatDetailState {
    /// 尚未选中单聊（或刚刷新完，等待切换/选中时再加载）。
    Empty,
    Loading {
        cid: String,
    },
    Ready {
        cid: String,
        messages: Vec<ChatMessage>,
    },
    Failed {
        cid: String,
        message: String,
    },
}

pub struct Workbench {
    focus_handle: FocusHandle,
    /// 左侧两个分区标题的焦点句柄，保留手风琴标题的键盘 Tab 可达性。
    mention_header_focus: FocusHandle,
    chat_header_focus: FocusHandle,
    data: DataState,
    refreshing: bool,
    /// 当前刷新是否为手动触发（自动刷新不显示按钮加载态）。
    manual_refreshing: bool,
    /// 最近一次发起后台读取的时间（手动或自动）。
    last_refresh_attempt: Option<Instant>,
    /// 任务栏角标当前对应的本地自然日；跨零点后据此重算当日角标。
    badge_day: Option<NaiveDate>,
    /// 已有数据时刷新失败的提示（保留旧数据继续可读）。
    refresh_error: Option<String>,
    active_tab: WorkbenchTab,
    /// 左侧 `@我 / @所有人` 手风琴分区是否展开（默认与单聊分区同时展开）。
    mention_open: bool,
    /// 左侧 `单聊` 手风琴分区是否展开。
    chat_open: bool,
    /// `@我 / @所有人` 列表的时间范围筛选（默认只看当日）。
    mention_period: TimePeriod,
    /// `单聊` 列表的时间范围筛选（默认只看当日）。
    chat_period: TimePeriod,
    groups_list: Entity<ListState<MentionGroupsDelegate>>,
    chats_list: Entity<ListState<SingleChatsDelegate>>,
    selected_group: Option<String>,
    /// 当前群详情最多渲染多少条提及消息（最新在前，可点“加载更多”增加）。
    mention_limit: usize,
    selected_chat: Option<String>,
    chat_detail: ChatDetailState,
    /// 已读取过的单聊记录，cid → 最近消息（刷新时清空）。
    chat_cache: HashMap<String, Vec<ChatMessage>>,
    detail_scroll: ScrollHandle,
    load_task: Task<()>,
    chat_task: Task<()>,
    auto_refresh_task: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Workbench {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::build(window, cx, true)
    }

    /// 把键盘焦点放回钉钉工作台，供切回本页或从浮层返回时恢复键位上下文。
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus_handle.focus(window, cx);
    }

    /// 只搭界面骨架，不读取本机钉钉数据（界面测试用，避免碰到真实数据）。
    #[cfg(test)]
    pub(crate) fn new_for_test(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::build(window, cx, false)
    }

    fn build(window: &mut Window, cx: &mut Context<Self>, auto_load: bool) -> Self {
        let groups_list =
            cx.new(|cx| ListState::new(MentionGroupsDelegate::new(), window, cx).searchable(true));
        let chats_list =
            cx.new(|cx| ListState::new(SingleChatsDelegate::new(), window, cx).searchable(true));

        let mut subscriptions = vec![
            cx.subscribe_in(
                &groups_list,
                window,
                |this, list, event: &ListEvent, window, cx| match event {
                    ListEvent::Select(ix) | ListEvent::Confirm(ix) => {
                        if let Some(cid) = list.read(cx).delegate().cid_at(ix.row) {
                            this.select_group(cid, cx);
                        }
                    }
                    ListEvent::Cancel => {
                        this.resync_group_selection(window, cx);
                        cx.notify();
                    }
                },
            ),
            cx.subscribe_in(
                &chats_list,
                window,
                |this, list, event: &ListEvent, window, cx| match event {
                    ListEvent::Select(ix) | ListEvent::Confirm(ix) => {
                        if let Some(cid) = list.read(cx).delegate().cid_at(ix.row) {
                            this.select_chat(cid, window, cx);
                        }
                    }
                    ListEvent::Cancel => {
                        let changed = this.resync_chat_selection(window, cx);
                        if changed {
                            if let Some(cid) = this.selected_chat.clone() {
                                this.open_chat_detail(cid, window, cx);
                            }
                        }
                        cx.notify();
                    }
                },
            ),
        ];
        if auto_load {
            // 窗口重新激活时，若数据已过期（如睡眠/锁屏期间定时器被推迟）则补一次刷新。
            subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.auto_refresh(window, cx);
                }
            }));
        }
        subscriptions
            .push(cx.observe_global::<crate::shortcuts::ShortcutSettings>(|_, cx| cx.notify()));

        let mut this = Self {
            focus_handle: cx.focus_handle(),
            mention_header_focus: cx.focus_handle(),
            chat_header_focus: cx.focus_handle(),
            data: DataState::Loading,
            refreshing: false,
            manual_refreshing: false,
            last_refresh_attempt: None,
            badge_day: None,
            refresh_error: None,
            active_tab: WorkbenchTab::Mentions,
            mention_open: true,
            chat_open: true,
            mention_period: TimePeriod::Today,
            chat_period: TimePeriod::Today,
            groups_list,
            chats_list,
            selected_group: None,
            mention_limit: MENTION_PAGE_SIZE,
            selected_chat: None,
            chat_detail: ChatDetailState::Empty,
            chat_cache: HashMap::new(),
            detail_scroll: ScrollHandle::new(),
            load_task: Task::ready(()),
            chat_task: Task::ready(()),
            auto_refresh_task: Task::ready(()),
            _subscriptions: subscriptions,
        };
        this.focus_handle.focus(window, cx);
        if auto_load {
            this.start_load(window, cx);
            this.auto_refresh_task = cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor().timer(AUTO_REFRESH_INTERVAL).await;
                    let alive = this
                        .update_in(cx, |this, window, cx| {
                            this.auto_refresh(window, cx);
                        })
                        .is_ok();
                    if !alive {
                        break;
                    }
                }
            });
        }
        this
    }

    // ---------- 数据加载 ----------

    /// 开始（或重新）读取钉钉数据；不阻塞界面。
    fn start_load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refreshing = true;
        self.refresh_error = None;
        self.last_refresh_attempt = Some(Instant::now());
        cx.notify();

        self.load_task = cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async { dingtalk::load_workbench_data() })
                .await;

            this.update_in(cx, |this, window, cx| {
                this.refreshing = false;
                this.manual_refreshing = false;
                match result {
                    Ok(data) => {
                        this.refresh_error = None;
                        this.apply_data(Arc::new(data), window, cx);
                    }
                    Err(err) => {
                        let message = format!("{err:#}");
                        if matches!(this.data, DataState::Ready(_)) {
                            // 保留上一次的数据，仅在详情顶部提示刷新失败。
                            this.refresh_error = Some(message);
                        } else {
                            this.data = DataState::Failed(message);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// 手动刷新（保留旧数据直到新数据就绪）。
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.refreshing {
            return;
        }
        self.manual_refreshing = true;
        self.start_load(window, cx);
    }

    /// 自动刷新：距上次刷新尝试已满一个间隔且当前空闲时，静默发起后台读取。
    fn auto_refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_badge_for_today(window);
        if self.refreshing
            || !is_refresh_due(
                self.last_refresh_attempt,
                Instant::now(),
                AUTO_REFRESH_INTERVAL,
            )
        {
            return;
        }
        self.start_load(window, cx);
    }

    /// 跨过本地零点后，用现有数据重算一次当日角标（昨天的消息不再计入）。
    fn refresh_badge_for_today(&mut self, window: &Window) {
        let now = Local::now();
        let today = now.date_naive();
        if self.badge_day == Some(today) {
            return;
        }
        if let DataState::Ready(data) = &self.data {
            crate::taskbar::update(window, &data.daily_counts(&now));
            self.badge_day = Some(today);
        }
    }

    /// 首次加载失败后的重试：回到加载态再读一次。
    fn retry_load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.refreshing {
            return;
        }
        if !matches!(self.data, DataState::Ready(_)) {
            self.data = DataState::Loading;
        }
        self.manual_refreshing = true;
        self.start_load(window, cx);
    }

    fn apply_data(
        &mut self,
        data: Arc<WorkbenchData>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = Local::now();
        self.badge_day = Some(now.date_naive());
        crate::taskbar::update(window, &data.daily_counts(&now));

        let groups = data.mention_groups.clone();
        let chats = data.single_chats.clone();

        let group_cids: HashSet<&str> = groups.iter().map(|g| g.cid.as_str()).collect();
        let chat_cids: HashSet<&str> = chats.iter().map(|c| c.cid.as_str()).collect();

        self.selected_group = self
            .selected_group
            .clone()
            .filter(|cid| group_cids.contains(cid.as_str()))
            .or_else(|| groups.first().map(|g| g.cid.clone()));
        self.selected_chat = self
            .selected_chat
            .clone()
            .filter(|cid| chat_cids.contains(cid.as_str()))
            .or_else(|| chats.first().map(|c| c.cid.clone()));

        let previous_detail = std::mem::replace(&mut self.chat_detail, ChatDetailState::Empty);
        self.chat_cache.clear();
        self.data = DataState::Ready(data);

        let groups_arc = Arc::new(groups);
        self.groups_list.update(cx, |state, cx| {
            state.delegate_mut().set_groups(groups_arc);
            cx.notify();
        });

        let chats_arc = Arc::new(chats);
        self.chats_list.update(cx, |state, cx| {
            state.delegate_mut().set_chats(chats_arc);
            cx.notify();
        });

        // 当前时段筛选（默认当日）可能隐藏之前的选中项，按可见列表补正高亮。
        self.resync_group_selection(window, cx);
        self.resync_chat_selection(window, cx);
        if self.active_tab == WorkbenchTab::SingleChats
            && let Some(cid) = self.selected_chat.clone()
        {
            let keep_showing = matches!(
                &previous_detail,
                ChatDetailState::Ready { cid: loaded, .. } if loaded == &cid
            );
            if keep_showing {
                // 后台刷新：保留当前会话消息与滚动位置，静默重载最新消息。
                self.chat_detail = previous_detail;
                self.reload_chat_detail(cid, window, cx);
            } else {
                self.open_chat_detail(cid, window, cx);
            }
        }
    }

    // ---------- 选择与详情 ----------

    fn select_group(&mut self, cid: String, cx: &mut Context<Self>) {
        let changed = self.selected_group.as_deref() != Some(cid.as_str())
            || self.active_tab != WorkbenchTab::Mentions;
        if changed {
            self.selected_group = Some(cid);
            self.active_tab = WorkbenchTab::Mentions;
            self.mention_limit = MENTION_PAGE_SIZE;
            cx.notify();
        }
    }

    fn select_chat(&mut self, cid: String, window: &mut Window, cx: &mut Context<Self>) {
        let already_loaded = matches!(
            &self.chat_detail,
            ChatDetailState::Ready { cid: loaded, .. } if loaded == &cid
        );
        let already_loading = matches!(
            &self.chat_detail,
            ChatDetailState::Loading { cid: loading } if loading == &cid
        );
        self.selected_chat = Some(cid.clone());
        // 两个列表同时可见，点哪一侧的列表就把右侧详情切到哪一侧。
        self.active_tab = WorkbenchTab::SingleChats;
        cx.notify();
        if !(already_loaded || already_loading) {
            self.open_chat_detail(cid, window, cx);
        }
    }

    // ---------- 时段筛选 ----------

    fn set_mention_period(
        &mut self,
        period: TimePeriod,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mention_period == period {
            return;
        }
        self.mention_period = period;
        self.groups_list.update(cx, |state, cx| {
            state.delegate_mut().set_period(period);
            cx.notify();
        });
        self.resync_group_selection(window, cx);
        cx.notify();
    }

    fn set_chat_period(&mut self, period: TimePeriod, window: &mut Window, cx: &mut Context<Self>) {
        if self.chat_period == period {
            return;
        }
        self.chat_period = period;
        self.chats_list.update(cx, |state, cx| {
            state.delegate_mut().set_period(period);
            cx.notify();
        });
        let changed = self.resync_chat_selection(window, cx);
        if self.active_tab == WorkbenchTab::SingleChats {
            let needs_load = match (&self.selected_chat, &self.chat_detail) {
                (Some(cid), ChatDetailState::Ready { cid: loaded, .. }) => loaded != cid,
                (Some(_), ChatDetailState::Loading { .. }) => false,
                (Some(_), _) => true,
                (None, _) => false,
            };
            if changed || needs_load {
                if let Some(cid) = self.selected_chat.clone() {
                    self.open_chat_detail(cid, window, cx);
                }
            }
        }
        cx.notify();
    }

    fn set_tab(&mut self, tab: WorkbenchTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_tab == tab {
            return;
        }
        self.active_tab = tab;
        match tab {
            WorkbenchTab::Mentions => {
                self.resync_group_selection(window, cx);
            }
            WorkbenchTab::SingleChats => {
                let changed = self.resync_chat_selection(window, cx);
                let needs_load = match (&self.selected_chat, &self.chat_detail) {
                    (Some(cid), ChatDetailState::Ready { cid: loaded, .. }) => loaded != cid,
                    (Some(_), ChatDetailState::Loading { .. }) => false,
                    (Some(_), _) => true,
                    (None, _) => false,
                };
                if changed || needs_load {
                    if let Some(cid) = self.selected_chat.clone() {
                        self.open_chat_detail(cid, window, cx);
                    }
                }
            }
        }
        cx.notify();
    }

    /// 把列表高亮同步到当前选中的群；选中项不可见时退回第一个可见群。
    fn resync_group_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.selected_group.clone();
        let (row, fallback) = {
            let delegate = self.groups_list.read(cx).delegate();
            match selected.as_deref().and_then(|cid| delegate.index_of(cid)) {
                Some(row) => (Some(row), None),
                None => (None, delegate.cid_at(0)),
            }
        };
        let (row, new_cid) = match row {
            Some(row) => (Some(row), selected.clone()),
            None => {
                let row = fallback
                    .as_deref()
                    .and_then(|cid| self.groups_list.read(cx).delegate().index_of(cid));
                (row, fallback)
            }
        };
        let changed = new_cid != selected;
        self.selected_group = new_cid;
        if changed {
            self.mention_limit = MENTION_PAGE_SIZE;
        }
        self.groups_list.update(cx, |state, cx| {
            state.set_selected_index(row.map(IndexPath::new), window, cx);
            cx.notify();
        });
    }

    /// 展开更多 `@我 / @所有人` 详情消息。
    fn show_more_mentions(&mut self) {
        self.mention_limit = self.mention_limit.saturating_add(MENTION_PAGE_SIZE);
    }

    /// 把列表高亮同步到当前选中的联系人；返回是否改动了选中项。
    fn resync_chat_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let selected = self.selected_chat.clone();
        let (row, fallback) = {
            let delegate = self.chats_list.read(cx).delegate();
            match selected.as_deref().and_then(|cid| delegate.index_of(cid)) {
                Some(row) => (Some(row), None),
                None => (None, delegate.cid_at(0)),
            }
        };
        let (row, new_cid) = match row {
            Some(row) => (Some(row), selected.clone()),
            None => {
                let row = fallback
                    .as_deref()
                    .and_then(|cid| self.chats_list.read(cx).delegate().index_of(cid));
                (row, fallback.clone())
            }
        };
        let changed = new_cid != selected;
        self.selected_chat = new_cid;
        self.chats_list.update(cx, |state, cx| {
            state.set_selected_index(row.map(IndexPath::new), window, cx);
            cx.notify();
        });
        changed
    }

    /// 读取并展示某个单聊会话的最近消息（命中缓存则立即展示）。
    fn open_chat_detail(&mut self, cid: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(messages) = self.chat_cache.get(&cid).cloned() {
            self.chat_detail = ChatDetailState::Ready { cid, messages };
            self.detail_scroll.scroll_to_bottom();
            cx.notify();
            return;
        }
        self.load_chat_detail(cid, window, cx, false);
    }

    /// 刷新后的当前会话静默重载：保留旧消息展示与滚动位置。
    fn reload_chat_detail(&mut self, cid: String, window: &mut Window, cx: &mut Context<Self>) {
        self.load_chat_detail(cid, window, cx, true);
    }

    /// 当前详情滚动位置是否已接近底部。
    fn detail_scroll_at_bottom(&self) -> bool {
        scroll_offset_at_bottom(
            self.detail_scroll.offset().y,
            self.detail_scroll.max_offset().y,
        )
    }

    /// 在后台读取某个单聊会话的消息并更新详情。
    ///
    /// * `silent == false`：首次打开/切换会话，先显示加载态，完成后滚到底部。
    /// * `silent == true`：后台刷新，继续展示旧消息；仅消息内容变化且原本在底部时才滚到底部。
    fn load_chat_detail(
        &mut self,
        cid: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        silent: bool,
    ) {
        let DataState::Ready(data) = &self.data else {
            return;
        };
        let Some(chat) = data.single_chats.iter().find(|c| c.cid == cid) else {
            return;
        };

        let snapshot_db = data.snapshot_db.clone();
        let me_uid = data.my_uid.clone();
        let my_name = data.my_name.clone();
        let peer_name = chat.peer_name.clone();

        let previous_messages = if silent {
            match &self.chat_detail {
                ChatDetailState::Ready {
                    cid: loaded,
                    messages,
                } if loaded == &cid => Some(messages.clone()),
                _ => None,
            }
        } else {
            self.chat_detail = ChatDetailState::Loading { cid: cid.clone() };
            cx.notify();
            None
        };
        let was_at_bottom = self.detail_scroll_at_bottom();

        let request_cid = cid.clone();
        self.chat_task = cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    dingtalk::load_chat_messages(
                        &snapshot_db,
                        &request_cid,
                        &me_uid,
                        &my_name,
                        &peer_name,
                        dingtalk::CHAT_MESSAGE_LIMIT,
                    )
                })
                .await;

            this.update_in(cx, |this, _window, cx| {
                // 用户可能已经切到别的会话，过期结果直接丢弃。
                if this.selected_chat.as_deref() != Some(cid.as_str()) {
                    return;
                }
                match result {
                    Ok(messages) => {
                        let changed = previous_messages.as_deref() != Some(messages.as_slice());
                        this.chat_cache.insert(cid.clone(), messages.clone());
                        this.chat_detail = ChatDetailState::Ready { cid, messages };
                        if !silent || (changed && was_at_bottom) {
                            this.detail_scroll.scroll_to_bottom();
                        }
                    }
                    Err(err) => {
                        if silent && previous_messages.is_some() {
                            // 静默重载失败时保留旧消息，下一次刷新再重试。
                        } else {
                            this.chat_detail = ChatDetailState::Failed {
                                cid,
                                message: format!("{err:#}"),
                            };
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        });
    }

    // ---------- 快捷键动作 ----------

    fn on_refresh(&mut self, _: &Refresh, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh(window, cx);
    }

    fn on_focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        match self.active_tab {
            WorkbenchTab::Mentions => {
                self.groups_list
                    .update(cx, |state, cx| state.focus(window, cx));
            }
            WorkbenchTab::SingleChats => {
                self.chats_list
                    .update(cx, |state, cx| state.focus(window, cx));
            }
        }
    }

    fn on_show_mentions(&mut self, _: &ShowMentions, window: &mut Window, cx: &mut Context<Self>) {
        self.set_tab(WorkbenchTab::Mentions, window, cx);
    }

    fn on_show_single_chats(
        &mut self,
        _: &ShowSingleChats,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_tab(WorkbenchTab::SingleChats, window, cx);
    }

    // ---------- 渲染 ----------

    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (status, updated) = match &self.data {
            DataState::Loading => ("正在读取本机钉钉数据…".to_string(), None),
            DataState::Failed(_) => ("未读取到本机钉钉数据".to_string(), None),
            DataState::Ready(data) => (
                format!(
                    "{} · 本机钉钉 · @我 / @所有人 {} 条 · 单聊 {} 人",
                    data.my_name,
                    data.total_mentions(),
                    data.single_chats.len()
                ),
                Some(data.loaded_at.format("%H:%M:%S").to_string()),
            ),
        };
        let busy = self.refreshing || matches!(self.data, DataState::Loading);
        let refresh_tooltip = match crate::shortcuts::binding_label(
            cx,
            crate::shortcuts::ShortcutId::RefreshWorkbench,
        ) {
            Some(shortcut) => format!(
                "每 {} 秒自动刷新；点击或按 {shortcut} 立即刷新",
                AUTO_REFRESH_INTERVAL.as_secs()
            ),
            None => format!(
                "每 {} 秒自动刷新；点击立即刷新",
                AUTO_REFRESH_INTERVAL.as_secs()
            ),
        };

        h_flex()
            .h(rems(3.75))
            .flex_none()
            .w_full()
            .px_4()
            .gap_3()
            .items_center()
            .bg(theme.background)
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .items_center()
                    .child(
                        Icon::new(IconName::LayoutDashboard)
                            .small()
                            .text_color(theme.muted_foreground),
                    )
                    .child(div().text_base().font_semibold().child(APP_TITLE)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(status),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_3()
                    .items_center()
                    .when_some(updated, |el, updated| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(format!("更新于 {updated}")),
                        )
                    })
                    .child(
                        Button::new("refresh")
                            .outline()
                            .small()
                            .icon(IconName::RefreshCw)
                            .label("刷新")
                            .tooltip(refresh_tooltip)
                            .loading(self.manual_refreshing)
                            .disabled(busy)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.refresh(window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    /// 底部状态栏：显示当日有消息的对象分项（与任务栏悬停提示同一口径）。
    fn render_footer(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let summary = match &self.data {
            DataState::Ready(data) => data.daily_counts(&Local::now()).summary(),
            DataState::Loading => "今日统计加载中…".to_string(),
            DataState::Failed(_) => "今日统计暂不可用".to_string(),
        };
        h_flex()
            .id("workbench-daily-summary")
            .test_support()
            .aria_label(summary.clone())
            .h(rems(1.75))
            .flex_none()
            .w_full()
            .px_4()
            .items_center()
            .bg(theme.background)
            .border_t_1()
            .border_color(theme.border)
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(summary)
            .into_any_element()
    }
}

impl Render for Workbench {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let background = cx.theme().background;
        let foreground = cx.theme().foreground;
        v_flex()
            .id("workbench-root")
            .test_support()
            .key_context("Workbench")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_refresh))
            .on_action(cx.listener(Self::on_focus_search))
            .on_action(cx.listener(Self::on_show_mentions))
            .on_action(cx.listener(Self::on_show_single_chats))
            .size_full()
            .bg(background)
            .text_color(foreground)
            .child(self.render_header(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_sidebar(cx))
                    .child(self.render_detail(cx)),
            )
            .child(self.render_footer(cx))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use chrono::Local;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{AppContext as _, Pixels, ScrollDelta, TestAppContext, point, px, size};

    use super::{Workbench, is_refresh_due, scroll_offset_at_bottom};
    use crate::dingtalk::{MentionGroup, MentionMessage, SingleChat, WorkbenchData};

    fn test_workbench_data() -> WorkbenchData {
        let now = Local::now();
        let timestamp = now.timestamp_millis();
        let mention_groups = (0..20)
            .map(|i| MentionGroup {
                cid: format!("group-{i}"),
                title: format!("群聊 {i}"),
                preview: format!("最新消息 {i}"),
                latest_at: timestamp,
                mentions: vec![MentionMessage {
                    mid: i as i64,
                    sender_name: "测试".into(),
                    created_at: timestamp,
                    text: format!("@我 消息 {i}"),
                }],
            })
            .collect();
        let single_chats = (0..20)
            .map(|i| SingleChat {
                cid: format!("chat-{i}"),
                peer_uid: format!("uid-{i}"),
                peer_name: format!("联系人 {i}"),
                unread: 0,
                last_activity: timestamp,
                preview: format!("预览 {i}"),
            })
            .collect();
        WorkbenchData {
            my_uid: "1".into(),
            my_name: "测试".into(),
            source_root: String::new(),
            snapshot_db: std::path::PathBuf::new(),
            mention_groups,
            single_chats,
            loaded_at: now,
        }
    }

    fn open_workbench(
        cx: &mut TestAppContext,
        width: f32,
        height: f32,
    ) -> (
        gpui_kit::WindowHandle<Workbench>,
        gpui_kit::Entity<Workbench>,
    ) {
        let handle = cx.open_window(size(px(width), px(height)), |window, cx| {
            Workbench::new_for_test(window, cx)
        });
        let workbench = handle.entity(cx).expect("工作台根视图已创建");
        let data = Arc::new(test_workbench_data());
        handle
            .update(cx, |this, window, cx| {
                this.apply_data(data, window, cx);
            })
            .expect("应用测试数据");
        (handle, workbench)
    }

    fn approx_eq(a: Pixels, b: Pixels) -> bool {
        (a - b).abs() <= px(1.5)
    }

    #[gpui_kit::test]
    fn sidebar_fills_height_and_does_not_scroll_outer_area(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (handle, _) = open_workbench(cx, 1180., 760.);
        let any_handle = handle.into();

        cx.update_window(any_handle, |_, window, cx| {
            window.render_frame(cx);
            let sidebar = window.find("workbench-sidebar").bounds();
            let footer = window.find("workbench-daily-summary").bounds();
            let card = window.find("workbench-sections").bounds();
            let mentions = window.find(("workbench-section", 0usize)).bounds();
            let chats = window.find(("workbench-section", 1usize)).bounds();
            let mentions_list = window.find(("workbench-section-list", 0usize)).bounds();
            let chats_list = window.find(("workbench-section-list", 1usize)).bounds();

            assert!(
                approx_eq(sidebar.top(), px(60.)),
                "侧栏紧贴工作台标题栏下方：{sidebar:?}"
            );
            assert!(
                approx_eq(footer.bottom(), window.viewport_size().height),
                "底部状态栏应贴住窗口底部：{footer:?}"
            );
            assert!(
                approx_eq(sidebar.bottom(), footer.top()),
                "侧栏应占满状态栏上方的剩余高度：sidebar={sidebar:?}, footer={footer:?}"
            );
            assert!(
                approx_eq(card.top() - sidebar.top(), sidebar.bottom() - card.bottom()),
                "卡片上下留白应一致，不能因外层滚动把顶部挤出：card={card:?}, sidebar={sidebar:?}"
            );
            assert!(card.top() >= sidebar.top() && card.bottom() <= sidebar.bottom());
            assert!(
                mentions.bottom() <= chats.top() + px(1.),
                "两个分区不能重叠：mentions={mentions:?}, chats={chats:?}"
            );
            assert!(
                chats.bottom() <= card.bottom() && mentions.top() >= card.top(),
                "分区必须完整落在卡片内：card={card:?}, mentions={mentions:?}, chats={chats:?}"
            );
            assert!(
                approx_eq(mentions.size.height, chats.size.height),
                "两个分区同时展开时应均分高度：mentions={mentions:?}, chats={chats:?}"
            );
            assert!(
                mentions_list.bottom() <= mentions.bottom()
                    && chats_list.bottom() <= chats.bottom(),
                "列表必须完整落在各自分区内：mentions={mentions_list:?}, chats={chats_list:?}"
            );

            // 在分区标题上滚滚轮，外层侧栏不能跟着滚动。
            let card_before = card;
            let mentions_before = mentions;
            window.scroll(
                ("workbench-section-header", 0usize),
                ScrollDelta::Pixels(point(px(0.), px(-120.))),
                cx,
            );
            window.render_frame(cx);
            let card_after = window.find("workbench-sections").bounds();
            let mentions_after = window.find(("workbench-section", 0usize)).bounds();
            assert_eq!(card_after, card_before, "滚轮不应滚动侧栏外层容器");
            assert_eq!(
                mentions_after, mentions_before,
                "分区标题和列表不应随外层滚动"
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn footer_shows_today_object_counts(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (handle, _) = open_workbench(cx, 1180., 760.);
        let any_handle = handle.into();

        cx.update_window(any_handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("workbench-daily-summary").is_some(),
                "底部状态栏显示当日统计"
            );
            window.find_by_label("今日：@ 群 20 · 单聊 20 人");
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn sidebar_lists_scroll_internally_and_collapse_expands_the_other(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (handle, workbench) = open_workbench(cx, 1180., 760.);
        let any_handle = handle.into();

        cx.update_window(any_handle, |_, window, cx| {
            window.render_frame(cx);
            let card_before = window.find("workbench-sections").bounds();
            let offset_before = workbench
                .read(cx)
                .groups_list
                .read(cx)
                .scroll_handle()
                .offset();

            // 列表内部仍可用滚轮滚动，且不会带动外层卡片。
            window.scroll(
                ("workbench-section-list", 0usize),
                ScrollDelta::Pixels(point(px(0.), px(-160.))),
                cx,
            );
            window.render_frame(cx);
            let offset_after = workbench
                .read(cx)
                .groups_list
                .read(cx)
                .scroll_handle()
                .offset();
            assert!(
                offset_after.y < offset_before.y,
                "群聊列表内部应能滚动：before={offset_before:?}, after={offset_after:?}"
            );
            assert_eq!(
                window.find("workbench-sections").bounds(),
                card_before,
                "列表内部滚动不应移动外层卡片"
            );

            // 收起第一个分区后，第二个分区应占满剩余高度。
            window.click(("workbench-section-header", 0usize), cx);
            window.render_frame(cx);
            let mentions = window.find(("workbench-section", 0usize)).bounds();
            let chats = window.find(("workbench-section", 1usize)).bounds();
            let card = window.find("workbench-sections").bounds();
            assert!(
                mentions.size.height < px(48.),
                "收起后只保留标题行：mentions={mentions:?}"
            );
            assert!(
                chats.size.height > card.size.height - px(48.),
                "另一个分区应占满卡片剩余高度：card={card:?}, chats={chats:?}"
            );
            assert!(
                chats.bottom() <= card.bottom(),
                "展开的分区不能溢出卡片：card={card:?}, chats={chats:?}"
            );

            // 再点一次恢复展开。
            window.click(("workbench-section-header", 0usize), cx);
            window.render_frame(cx);
            let mentions = window.find(("workbench-section", 0usize)).bounds();
            let chats = window.find(("workbench-section", 1usize)).bounds();
            assert!(approx_eq(mentions.size.height, chats.size.height));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn sidebar_fits_minimum_window_without_overflow(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (handle, _) = open_workbench(cx, 920., 600.);
        let any_handle = handle.into();

        cx.update_window(any_handle, |_, window, cx| {
            window.render_frame(cx);
            let sidebar = window.find("workbench-sidebar").bounds();
            let card = window.find("workbench-sections").bounds();
            let mentions = window.find(("workbench-section", 0usize)).bounds();
            let chats = window.find(("workbench-section", 1usize)).bounds();
            let mentions_list = window.find(("workbench-section-list", 0usize)).bounds();
            let chats_list = window.find(("workbench-section-list", 1usize)).bounds();

            assert!(
                approx_eq(card.bottom(), sidebar.bottom() - px(8.)),
                "卡片应占满侧栏内容区：card={card:?}, sidebar={sidebar:?}"
            );
            assert!(
                chats.bottom() <= card.bottom() && mentions.bottom() <= chats.top() + px(1.),
                "最小窗口下分区不能溢出：card={card:?}, mentions={mentions:?}, chats={chats:?}"
            );
            assert!(
                mentions_list.bottom() <= mentions.bottom()
                    && chats_list.bottom() <= chats.bottom(),
                "最小窗口下列表不能溢出分区：mentions={mentions_list:?}, chats={chats_list:?}"
            );
            assert!(
                mentions_list.size.height > px(0.) && chats_list.size.height > px(0.),
                "最小窗口下两个列表仍应有可见高度"
            );
        })
        .unwrap();
    }

    #[test]
    fn refresh_is_due_after_interval() {
        let now = Instant::now();
        let interval = Duration::from_secs(60);

        assert!(is_refresh_due(None, now, interval));
        assert!(!is_refresh_due(
            now.checked_sub(Duration::from_secs(59)),
            now,
            interval
        ));
        assert!(is_refresh_due(
            now.checked_sub(Duration::from_secs(60)),
            now,
            interval
        ));
        assert!(is_refresh_due(
            now.checked_sub(Duration::from_secs(61)),
            now,
            interval
        ));
    }

    #[test]
    fn scroll_offset_bottom_detection() {
        // offset 为负值，底部时等于 -max_offset。
        assert!(scroll_offset_at_bottom(px(0.), px(0.)));
        assert!(scroll_offset_at_bottom(px(-120.), px(120.)));
        assert!(scroll_offset_at_bottom(px(-119.), px(120.)));
        assert!(!scroll_offset_at_bottom(px(-100.), px(120.)));
    }
}
