//! 最小行动工作区视图：结构树 + 任务 / 待办 / 统计页签。
//!
//! 数据层（`Store` / `Model` / `Attachment`）不变，以 `Arc<Store>` 注入。根视图持有目标/分类/任务
//! 数据与当前选择，并在 `reload()` 时从 `Store` 重新载入。布局：任务页左侧是结构树（目标/分类 +
//! 任务计数），待办与统计页只留中央内容。
//! 交互通过 gpui 实体更新驱动重绘。
//!
//! 合并进 Ngy 工作台后，本视图作为 Dock 工作区中的一个页面嵌入；品牌栏、主题切换与
//! 应用级设置由外层工作台统一负责。

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use chrono::NaiveDate;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::clock::Clock;
use crate::common::DAILY_CAP_DEFAULT;
use crate::config::Bootstrap;
use crate::model::{
    Action, ActionId, ActionScope, Category, CategoryId, DeletionImpact, Goal, GoalId, ReviewStats,
    Task, TaskId,
};
use crate::palette::Palette;
use crate::store::Store;

use self::divider::Divider;
use self::style::{SCRIM, SurfaceExt, page_heading};

mod config_dialog;
mod create_dialog;
mod delete_dialog;
mod dialogs;
mod divider;
mod frequency_dialog;
mod media_player;
mod media_preview;
mod media_slider;
mod media_view;
mod note_panel;
mod rename_dialog;
mod reset_dialog;
mod rich_content;
mod rich_editor;
mod s3_media_dialog;
mod selection;
mod stats_view;
mod storage_dialog;
mod structure_tree;
mod style;
mod tabs;
mod task_editor;
mod task_list;
mod todo_state;
mod todo_view;
mod toolbar;

pub use self::media_preview::{MediaPreview, PlayGate};
pub use self::selection::install_copy_shortcut;
pub use self::tabs::TodoTab;

/// 结构树中被重命名/删除的对象：目标或分类。
#[derive(Debug, Clone, Copy)]
pub(crate) enum StructTarget {
    /// 目标。
    Goal(GoalId),
    /// 分类。
    Category(CategoryId),
}

/// 当前打开的结构树对话框（重命名/删除/频率/重置进度），与任务内容编辑器可叠加显示。
#[derive(Clone)]
pub(crate) enum StructDialog {
    /// 重命名目标或分类。
    Rename(Entity<rename_dialog::RenameDialog>),
    /// 删除确认目标或分类。
    Delete(Entity<delete_dialog::DeleteDialog>),
    /// 编辑任务频率。
    Frequency(Entity<frequency_dialog::FrequencyDialog>),
    /// 重置任务复习进度（遗忘曲线归零）。
    Reset(Entity<reset_dialog::ResetDialog>),
    /// 新建目标 / 分类 / 任务。
    Create(Entity<create_dialog::CreateDialog>),
    /// 统一配置窗口（每日上限 / 存储地址 / 主题）。
    Config(Entity<config_dialog::ConfigDialog>),
    /// 从 S3 存储选择图片 / 音频 / 视频插入备注。
    S3Media(Entity<s3_media_dialog::S3MediaDialog>),
}

/// 结构树面板的默认宽度。
pub(crate) const STRUCTURE_WIDTH_DEFAULT: f32 = 240.0;
/// 结构树宽度的下限：再窄就放不下条目的名称与操作按钮。
///
/// 窗口最小尺寸由它和 [`MAIN_MIN_WIDTH`] 一起定，所以对启动代码可见。
pub const STRUCTURE_WIDTH_MIN: f32 = 180.0;
/// 结构树宽度的上限：再宽会把任务卡片挤到没法读。
const STRUCTURE_WIDTH_MAX: f32 = 520.0;
/// 右侧内容区的最小宽度：分隔条拖到这里就得停住，否则表单与按钮会被压变形。
pub const MAIN_MIN_WIDTH: f32 = 420.0;
/// 视口宽度的初始估计值：渲染首帧前先用它夹紧面板宽度（与初始窗口宽度一致）。
const VIEWPORT_WIDTH_DEFAULT: f32 = 1180.0;

/// 待办列表的默认宽度。
pub(crate) const TODO_LIST_WIDTH_DEFAULT: f32 = 400.0;
/// 待办列表宽度的下限：再窄就放不下任务名与操作按钮。
const TODO_LIST_WIDTH_MIN: f32 = 260.0;
/// 待办列表宽度的上限：再宽就把右侧备注面板挤没了。
const TODO_LIST_WIDTH_MAX: f32 = 640.0;

/// 拖动竖向分隔条时的起点，用来把鼠标位移换算成面板宽度。
#[derive(Debug, Clone, Copy)]
pub(crate) struct PanelResize {
    /// 按下时的鼠标横坐标。
    origin_x: f32,
    /// 按下时的面板宽度。
    origin_width: f32,
}

impl PanelResize {
    /// 按鼠标当前横坐标算出新宽度，并夹在给定区间内。
    fn width_at(self, x: f32, min: f32, max: f32) -> f32 {
        (self.origin_width + x - self.origin_x).clamp(min, max)
    }
}

/// 待办页搜索栏里展开的筛选下拉。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FilterMenu {
    /// 按目标过滤。
    Goal,
    /// 按分类过滤。
    Category,
    /// 按任务过滤。
    Task,
}

/// 应用根视图：持有数据层与界面状态。
pub struct MinActionApp {
    store: Arc<Store>,
    clock: Arc<dyn Clock>,
    /// 启动目录解析器，供存储地址迁移使用。
    pub(crate) bootstrap: Bootstrap,

    /// 全部目标，供结构树渲染。
    pub(crate) all_goals: Vec<Goal>,
    /// 全部分类，供结构树渲染。
    pub(crate) all_categories: Vec<Category>,
    /// 全部任务，供结构树计数与任务页渲染。
    pub(crate) all_tasks: Vec<Task>,
    /// 每个分类下的任务数，供结构树展示条数。
    pub(crate) task_counts: HashMap<CategoryId, usize>,
    /// 当前选中的目标；`None` 表示全部。
    pub(crate) selected_goal: Option<GoalId>,
    /// 当前选中的分类。
    pub(crate) selected_category: Option<CategoryId>,
    /// 当前中央区页签。
    pub(crate) tab: TodoTab,
    /// 主窗口视口宽度（每次渲染刷新）：用来给右侧内容留出最小宽度。
    pub(crate) viewport_width: f32,
    /// 结构树面板当前宽度，拖动分隔条时改变。
    pub(crate) structure_width: f32,
    /// 正在拖动结构树分隔条时的起点；`None` 表示未在拖动。
    pub(crate) structure_resize: Option<PanelResize>,
    /// 待办列表当前宽度，拖动分隔条时改变。
    pub(crate) todo_list_width: f32,
    /// 正在拖动待办列表分隔条时的起点；`None` 表示未在拖动。
    pub(crate) todo_list_resize: Option<PanelResize>,
    /// 「编辑」下拉是否展开。
    pub(crate) menu_open: bool,
    /// 当前在任务页右侧打开的任务编辑器；`None` 表示显示任务列表。
    pub(crate) editing: Option<Entity<task_editor::TaskEditor>>,
    /// 当前在任务页右侧打开的「添加任务」表单；`None` 表示显示任务列表。
    pub(crate) creating: Option<Entity<create_dialog::CreateDialog>>,
    /// 当前打开的结构树对话框（重命名/删除/频率/统计/配置）；`None` 表示未打开。
    pub(crate) dialog: Option<StructDialog>,
    /// 今日行动（含已结算与顺延），供底部状态栏统计进度。
    pub(crate) today_actions: Vec<Action>,
    /// 待办页的筛选范围（默认今日）。
    pub(crate) todo_scope: ActionScope,
    /// 待办页的搜索关键字，与顶部搜索框同步。
    pub(crate) todo_keyword: String,
    /// 待办页只看某个任务的行动；`None` 表示不限任务。
    pub(crate) todo_task: Option<TaskId>,
    /// 待办页搜索栏当前展开的筛选下拉；`None` 表示都收起。
    pub(crate) filter_menu: Option<FilterMenu>,
    /// 当前筛选结果（累计已加载页），供待办页左侧列表渲染。
    pub(crate) todos: Vec<Action>,
    /// 待办分页游标，用于「加载更多」。
    pub(crate) todo_cursor: Option<(NaiveDate, i64)>,
    /// 当前筛选结果是否还有更早的页。
    pub(crate) todo_has_more: bool,
    /// 待办页里当前选中的行动；右侧备注面板展示它。
    pub(crate) selected_action: Option<ActionId>,
    /// 右侧备注面板；`None` 表示没有选中待办。
    pub(crate) note_panel: Option<Entity<note_panel::NotePanel>>,
    /// 待办页顶部搜索框状态，首帧渲染时创建。
    pub(crate) search_input: Option<Entity<InputState>>,
    /// 复习统计快照，供统计页渲染；`None` 表示读取失败。
    pub(crate) review_stats: Option<ReviewStats>,
    /// 每日行动上限（从设置读取，供工具栏与状态栏展示）。
    pub(crate) daily_cap: u8,
    /// 最近一次执行每日历史待办检查的本地日期（仅本进程缓存）。
    pub(crate) last_daily_check: Option<NaiveDate>,
    /// 手工清理历史待办后的结果提示；切换范围或筛选条件时清空。
    pub(crate) history_notice: Option<String>,
    /// 当前主题取色板，主 `render` 中按当前主题刷新。
    pub(crate) palette: Palette,
}

impl MinActionApp {
    /// 构造根视图状态；默认启动目录，构造时即载入一次。
    pub fn new(store: Store, clock: Arc<dyn Clock>) -> Result<Self> {
        Self::with_bootstrap(store, clock, Bootstrap::system())
    }

    /// 注入启动目录解析器构造根视图，供需要自定义数据位置的场景使用。
    pub fn with_bootstrap(
        store: Store,
        clock: Arc<dyn Clock>,
        bootstrap: Bootstrap,
    ) -> Result<Self> {
        let mut app = Self {
            store: Arc::new(store),
            clock,
            bootstrap,
            all_goals: Vec::new(),
            all_categories: Vec::new(),
            all_tasks: Vec::new(),
            task_counts: HashMap::new(),
            selected_goal: None,
            selected_category: None,
            tab: TodoTab::Tasks,
            viewport_width: VIEWPORT_WIDTH_DEFAULT,
            structure_width: STRUCTURE_WIDTH_DEFAULT,
            structure_resize: None,
            todo_list_width: TODO_LIST_WIDTH_DEFAULT,
            todo_list_resize: None,
            menu_open: false,
            editing: None,
            creating: None,
            dialog: None,
            today_actions: Vec::new(),
            todo_scope: ActionScope::Today,
            todo_keyword: String::new(),
            todo_task: None,
            filter_menu: None,
            todos: Vec::new(),
            todo_cursor: None,
            todo_has_more: false,
            selected_action: None,
            note_panel: None,
            search_input: None,
            review_stats: None,
            daily_cap: DAILY_CAP_DEFAULT,
            last_daily_check: None,
            history_notice: None,
            palette: Palette::default(),
        };
        app.reload()?;
        Ok(app)
    }

    /// 从数据层重新载入全部界面数据，并归一化选择。
    pub fn reload(&mut self) -> Result<()> {
        let deleted = self.run_daily_maintenance()?;
        if self
            .selected_action
            .is_some_and(|action| deleted.contains(&action))
        {
            self.selected_action = None;
            self.note_panel = None;
            self.close_s3_media_dialogs();
        }
        self.all_goals = self.store.goals()?;
        self.all_categories = self.store.all_categories()?;
        self.all_tasks = self.store.all_tasks()?;
        self.recompute_task_counts();

        self.normalize_selection();
        self.daily_cap = self.store.daily_cap()?;
        self.reload_today()?;
        self.reload_todos()?;
        self.refresh_stats()?;
        Ok(())
    }

    /// 重新计算复习统计快照，供统计页展示。
    pub(crate) fn refresh_stats(&mut self) -> Result<()> {
        let today = self.clock.today();
        self.review_stats = Some(
            self.store
                .review_stats(today, stats_view::STATS_WINDOW_DAYS)?,
        );
        Ok(())
    }

    /// 生成（幂等）并载入今日行动列表，覆盖 `today_actions`。
    pub(crate) fn reload_today(&mut self) -> Result<()> {
        let today = self.clock.today();
        let cap = self.store.daily_cap()?;
        self.store.generate_day(today, cap)?;
        self.today_actions = self.store.actions_on(today)?;
        Ok(())
    }

    /// 设置每日行动上限（写入设置并刷新今日行动与待办列表），越界返回 `InvalidValue`。
    pub(crate) fn set_daily_cap(&mut self, cap: u8) -> Result<()> {
        self.store.set_daily_cap(cap)?;
        self.daily_cap = self.store.daily_cap()?;
        self.reload_today()?;
        self.reload_todos()?;
        Ok(())
    }

    /// 按当前窗口宽度夹紧面板宽度：窗口变窄时先把结构树收回来，别让右侧内容变形。
    ///
    /// 每帧渲染时调用，视口宽度与结构树宽度都在这里归一化；
    /// 首帧之前用 [`VIEWPORT_WIDTH_DEFAULT`] 估计。
    pub(crate) fn fit_panel_widths(&mut self, viewport_width: f32) {
        self.viewport_width = viewport_width;
        self.structure_width = self
            .structure_width
            .min(self.structure_max_width())
            .max(STRUCTURE_WIDTH_MIN);
    }

    /// 结构树在当前窗口下能取的最大宽度：至少给右侧内容留 [`MAIN_MIN_WIDTH`]。
    ///
    /// 窗口窄到连下限都放不下时退回 [`STRUCTURE_WIDTH_MIN`]，保证返回值不会小于它。
    fn structure_max_width(&self) -> f32 {
        let room = self.viewport_width - divider::DIVIDER_HIT_WIDTH - MAIN_MIN_WIDTH;
        STRUCTURE_WIDTH_MAX.min(room.max(STRUCTURE_WIDTH_MIN))
    }

    /// 按下结构树分隔条：记下鼠标起点与此刻的面板宽度，作为拖动的基准。
    pub(crate) fn begin_structure_resize(&mut self, x: f32) {
        self.structure_resize = Some(PanelResize {
            origin_x: x,
            origin_width: self.structure_width,
        });
    }

    /// 拖动结构树分隔条：按相对起点的位移调整宽度，并夹在可读区间内。
    ///
    /// 上限还要看窗口宽度：右侧内容不能因为分隔条被拖到变形。
    pub(crate) fn drag_structure_resize(&mut self, x: f32) {
        if let Some(resize) = self.structure_resize {
            self.structure_width =
                resize.width_at(x, STRUCTURE_WIDTH_MIN, self.structure_max_width());
        }
    }

    /// 松开结构树分隔条：结束本次拖动（未在拖动时什么也不做）。
    pub(crate) fn end_structure_resize(&mut self) {
        self.structure_resize = None;
    }

    /// 按下待办列表分隔条：记下鼠标起点与此刻的列表宽度，作为拖动的基准。
    pub(crate) fn begin_todo_list_resize(&mut self, x: f32) {
        self.todo_list_resize = Some(PanelResize {
            origin_x: x,
            origin_width: self.todo_list_width,
        });
    }

    /// 拖动待办列表分隔条：按相对起点的位移调整宽度，并夹在可读区间内。
    pub(crate) fn drag_todo_list_resize(&mut self, x: f32) {
        if let Some(resize) = self.todo_list_resize {
            self.todo_list_width = resize.width_at(x, TODO_LIST_WIDTH_MIN, TODO_LIST_WIDTH_MAX);
        }
    }

    /// 松开待办列表分隔条：结束本次拖动（未在拖动时什么也不做）。
    pub(crate) fn end_todo_list_resize(&mut self) {
        self.todo_list_resize = None;
    }

    /// 切换到指定中央区页签；进入统计页前重新取数，避免展示过期内容。
    pub(crate) fn switch_tab(&mut self, tab: TodoTab) -> Result<()> {
        self.tab = tab;
        self.filter_menu = None;
        if tab == TodoTab::Stats {
            self.refresh_stats()?;
        }
        Ok(())
    }

    /// 展开 / 收起「编辑」下拉。
    pub(crate) fn toggle_menu(&mut self) {
        self.menu_open = !self.menu_open;
    }

    /// 关闭「编辑」下拉。
    pub(crate) fn close_menu(&mut self) {
        self.menu_open = false;
    }

    /// 用迁移后的新连接替换数据层并重载界面。
    pub(crate) fn replace_store(&mut self, store: Arc<Store>) -> Result<()> {
        self.store = store;
        self.selected_action = None;
        self.note_panel = None;
        self.history_notice = None;
        self.reload()?;
        Ok(())
    }

    /// 选中「全部」层级：清除目标与分类过滤。
    pub(crate) fn select_all(&mut self) {
        self.selected_goal = None;
        self.selected_category = None;
    }

    /// 选中目标，进入「目标」层级：展示该目标下所有任务，不自动选中分类。
    pub(crate) fn select_goal(&mut self, goal: GoalId) {
        self.selected_goal = Some(goal);
        self.selected_category = None;
    }

    /// 选中分类，进入「分类」层级，并同步其所属目标。
    pub(crate) fn select_category(&mut self, category: CategoryId) {
        self.selected_category = Some(category);
        if let Some(category) = self.all_categories.iter().find(|c| c.id == category) {
            self.selected_goal = Some(category.goal_id);
        }
    }

    /// 「添加任务」要落到哪个分类：当前选中的分类，没选中时回落到第一个分类。
    ///
    /// 打开表单前用它同步结构树的高亮，右侧「归属」与左侧选中项才不会各说各的。
    pub(crate) fn create_task_scope(&self) -> Option<CategoryId> {
        self.selected_category
            .or_else(|| self.all_categories.first().map(|category| category.id))
    }

    /// 校验当前选择仍指向存在的数据；失效时回落到更宽的层级。
    fn normalize_selection(&mut self) {
        let goal_valid = self
            .selected_goal
            .is_some_and(|goal| self.all_goals.iter().any(|g| g.id == goal));
        if !goal_valid {
            self.selected_goal = None;
        }
        let category_valid = self.selected_category.is_some_and(|category| {
            self.all_categories
                .iter()
                .any(|c| c.id == category && Some(c.goal_id) == self.selected_goal)
        });
        if !category_valid {
            self.selected_category = None;
        }
        let task_valid = self
            .todo_task
            .is_some_and(|task| self.all_tasks.iter().any(|t| t.id == task));
        if !task_valid {
            self.todo_task = None;
        }
    }

    /// 按当前层级过滤任务：「全部」返回所有，「目标」返回该目标下所有，「分类」返回该分类下所有。
    pub(crate) fn filtered_tasks(&self) -> Vec<&Task> {
        match (self.selected_goal, self.selected_category) {
            (None, _) => self.all_tasks.iter().collect(),
            (Some(goal), None) => self
                .all_tasks
                .iter()
                .filter(|task| {
                    self.all_categories
                        .iter()
                        .any(|c| c.goal_id == goal && c.id == task.category_id)
                })
                .collect(),
            (Some(_), Some(category)) => self
                .all_tasks
                .iter()
                .filter(|task| task.category_id == category)
                .collect(),
        }
    }

    /// 收起任务页右侧的任务编辑器，回到任务列表。
    pub(crate) fn close_editor(&mut self) {
        self.editing = None;
    }

    /// 关闭新建表单：弹窗与任务页内嵌的两种都算。
    pub(crate) fn close_dialog(&mut self) {
        self.dialog = None;
        self.creating = None;
    }

    /// 关闭指定的 S3 媒体选择对话框；异步插入结束时避免误关别的对话框。
    pub(crate) fn close_s3_media_dialog(&mut self, dialog_id: EntityId) {
        if let Some(StructDialog::S3Media(dialog)) = &self.dialog
            && dialog.entity_id() == dialog_id
        {
            self.dialog = None;
        }
    }

    /// 收起仍开着的 S3 媒体选择对话框（关闭 / 切换备注面板时调用）。
    pub(crate) fn close_s3_media_dialogs(&mut self) {
        if matches!(self.dialog, Some(StructDialog::S3Media(_))) {
            self.dialog = None;
        }
    }

    /// 任务页右侧是否正被「添加 / 编辑」表单占用（此时不显示页面标题）。
    fn task_form_open(&self) -> bool {
        self.tab == TodoTab::Tasks && (self.creating.is_some() || self.editing.is_some())
    }

    /// 删除一个目标将波及的范围（分类数、任务数），用于删除确认文案。
    pub(crate) fn goal_deletion_impact(&self, goal_id: GoalId) -> DeletionImpact {
        let cat_ids: Vec<CategoryId> = self
            .all_categories
            .iter()
            .filter(|c| c.goal_id == goal_id)
            .map(|c| c.id)
            .collect();
        let tasks = self
            .all_tasks
            .iter()
            .filter(|t| cat_ids.contains(&t.category_id))
            .count();
        DeletionImpact {
            categories: cat_ids.len(),
            tasks,
            pending_actions: 0,
        }
    }

    /// 删除一个分类将波及的范围（任务数），用于删除确认文案。
    pub(crate) fn category_deletion_impact(&self, category_id: CategoryId) -> DeletionImpact {
        let tasks = self
            .all_tasks
            .iter()
            .filter(|t| t.category_id == category_id)
            .count();
        DeletionImpact {
            categories: 0,
            tasks,
            pending_actions: 0,
        }
    }

    /// 按分类聚合任务数，供结构树展示条数。
    fn recompute_task_counts(&mut self) {
        let mut counts: HashMap<CategoryId, usize> = HashMap::new();
        for task in &self.all_tasks {
            *counts.entry(task.category_id).or_default() += 1;
        }
        self.task_counts = counts;
    }

    /// 目标下的任务总数：汇总其所有分类的计数。
    pub(crate) fn goal_task_count(&self, goal: GoalId) -> usize {
        self.all_categories
            .iter()
            .filter(|category| category.goal_id == goal)
            .map(|category| self.task_counts.get(&category.id).copied().unwrap_or(0))
            .sum()
    }

    /// 渲染右侧中央区内容（页签在顶部工具栏里切换）。
    ///
    /// 待办页要占满整块高度（左列表右备注各自滚动），不套外层滚动容器；
    /// 其余页签仍是「标题 + 可滚动内容」。
    fn render_main(&self, entity: Entity<Self>, search_input: &Entity<InputState>) -> AnyElement {
        if self.tab == TodoTab::Todos {
            return div()
                .id("main")
                .flex_1()
                .h_full()
                .min_w(px(0.))
                .child(
                    div()
                        .id("content")
                        .flex_1()
                        .h_full()
                        .min_h_0()
                        .min_w(px(0.))
                        .p_4()
                        .child(todo_view::render(entity, self, search_input)),
                )
                .into_any_element();
        }
        let palette = self.palette;
        let (heading, subtitle) = self.tab.heading();
        let form_open = self.task_form_open();
        // `main` 必须是 flex 容器，里面的 `content` 才能被限制在窗口高度内滚动；
        // 否则内容只是被裁掉，滚轮和滚动条都不会出现。
        div()
            .id("main")
            .flex()
            .flex_1()
            .h_full()
            .min_h_0()
            // `min_w(0)` 让这块可以被压窄：默认的自动最小尺寸等于内容的最小宽度，
            // 窗口一收窄它就顶住，右侧按钮不会跟着往左走。
            .min_w(px(0.))
            .child(
                div()
                    .id("content")
                    .flex_1()
                    .min_h_0()
                    .min_w(px(0.))
                    // 「添加 / 编辑」表单要按窗口高度铺满：此时 content 改为纵向 flex，
                    // 表单拿剩余高度、不整页滚动，滚动交给编辑区自己；
                    // 列表与统计页仍是可滚动的整页。
                    .when(form_open, |this| this.flex().flex_col())
                    .when(!form_open, |this| this.overflow_y_scroll())
                    .p_4()
                    .when(!form_open, |this| {
                        this.child(page_heading(heading, subtitle, &palette))
                    })
                    .child(self.render_tab_content(entity)),
            )
            .into_any_element()
    }

    /// 渲染当前页签下的内容（任务 / 统计；待办页在 `render_main` 里单独渲染）。
    fn render_tab_content(&self, entity: Entity<Self>) -> AnyElement {
        match self.tab {
            // 任务页右侧整块可能让位给「添加 / 编辑」表单，卡片列表在 `task_list` 里渲染。
            TodoTab::Tasks => self.render_task_list(entity),
            TodoTab::Todos => unreachable!("待办页在 render_main 里单独渲染"),
            TodoTab::Stats => div().child(stats_view::render(self)).into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests;

impl Render for MinActionApp {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, MinActionApp>,
    ) -> impl IntoElement {
        // 窗口缩放后按新宽度夹紧面板：右侧内容永远留够宽度。
        self.fit_panel_widths(window.viewport_size().width.as_f32());
        let entity = cx.entity();
        let search_input = self.ensure_search_input(window, cx);
        self.palette = Palette::from_cx(&*cx);
        div()
            .id("min-action-root")
            .test_support()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .child(self.render_toolbar(entity.clone()))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    // 结构树只在任务页出现：待办 / 统计页用整块宽度展示内容。
                    .when(self.tab.shows_structure(), |this| {
                        this.child(self.render_structure(entity.clone())).child(
                            divider::resize_handle(
                                Divider::Structure,
                                &self.palette,
                                entity.clone(),
                                MinActionApp::begin_structure_resize,
                                MinActionApp::drag_structure_resize,
                                MinActionApp::end_structure_resize,
                            ),
                        )
                    })
                    .child(self.render_main(entity.clone(), &search_input)),
            )
            .child(self.render_status_bar())
            .when_some(self.dialog.clone(), |this, dialog| {
                let child: AnyElement = match dialog {
                    StructDialog::Rename(d) => d.into_any_element(),
                    StructDialog::Delete(d) => d.into_any_element(),
                    StructDialog::Frequency(d) => d.into_any_element(),
                    StructDialog::Reset(d) => d.into_any_element(),
                    StructDialog::Create(d) => d.into_any_element(),
                    StructDialog::Config(d) => d.into_any_element(),
                    StructDialog::S3Media(d) => d.into_any_element(),
                };
                this.child(modal_overlay(child, &self.palette))
            })
    }
}

/// 居中的模态遮罩：半透明底色 + 中央卡片容器，包裹任意对话框内容。
///
/// `occlude` 让遮罩截断鼠标命中：gpui 用 `hitbox.is_hovered` 判定点击归属，
/// 遮罩若不拦截，遮住的下层元素仍被视为悬停，点击对话框时会把同一坐标下的
/// 任务卡片、工具栏按钮一起触发。
fn modal_overlay(child: impl IntoElement, palette: &Palette) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .bg(SCRIM)
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .child(div().surface_card(palette).shadow_lg().child(child))
}
