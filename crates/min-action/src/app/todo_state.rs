//! 待办页的状态与数据操作（018）：筛选、分页、结算、选中与备注面板生命周期。
//!
//! 这是 `MinActionApp` 的一个 impl 片段，单独成文件是为了让根视图保持在行数上限内。

use anyhow::Result;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use crate::common::TODO_PAGE_SIZE;
use crate::model::{ActionFilter, ActionId, ActionScope, ActionStatus, CategoryId, GoalId, TaskId};

use super::note_panel;
use super::{FilterMenu, MinActionApp};

impl MinActionApp {
    /// 执行每日一次的历史待办清理；当天已经检查过时直接返回空列表。
    pub(super) fn run_daily_maintenance(&mut self) -> Result<Vec<ActionId>> {
        let today = self.clock.today();
        if self.last_daily_check == Some(today) {
            return Ok(Vec::new());
        }
        let deleted = self.store.cleanup_history_actions_daily(today)?;
        self.last_daily_check = Some(today);
        if !deleted.is_empty() {
            tracing::info!(deleted = deleted.len(), "已清理备注为空且未完成的历史待办");
        }
        Ok(deleted)
    }

    /// 跨日或启动后的每日检查入口：清理历史待办，有删除时刷新界面数据。
    ///
    /// 返回是否真的删除了行动；当天已经检查过时直接返回 `false`。
    ///
    /// # Errors
    ///
    /// 读写失败时返回 [`anyhow::Error`]。
    pub fn check_daily_maintenance(&mut self, cx: &mut App) -> Result<bool> {
        let deleted = self.run_daily_maintenance()?;
        if deleted.is_empty() {
            return Ok(false);
        }
        self.apply_history_cleanup(&deleted, cx)?;
        Ok(true)
    }

    /// 手工立即清理历史待办：不受每日一次限制，返回删除条数并刷新界面。
    ///
    /// 清理规则与每日自动检查一致（今天之前、备注为空且未完成），
    /// 结果写入 [`Self::history_notice`] 供待办页展示。
    ///
    /// # Errors
    ///
    /// 读写失败时返回 [`anyhow::Error`]，事务会整体回滚。
    pub fn cleanup_history_now(&mut self, cx: &mut App) -> Result<usize> {
        let today = self.clock.today();
        let deleted = self.store.cleanup_history_actions(today)?;
        self.apply_history_cleanup(&deleted, cx)?;
        self.history_notice = Some(history_cleanup_notice(deleted.len()));
        Ok(deleted.len())
    }

    /// 历史待办清理后的公共收尾：收起被删行动的备注面板并刷新今日、待办与统计。
    fn apply_history_cleanup(&mut self, deleted: &[ActionId], cx: &mut App) -> Result<()> {
        self.history_notice = None;
        if self
            .selected_action
            .is_some_and(|action| deleted.contains(&action))
        {
            self.discard_note_panel(cx);
        }
        let today = self.clock.today();
        self.today_actions = self.store.actions_on(today)?;
        self.reload_todos()?;
        self.refresh_stats()?;
        Ok(())
    }

    /// 当前筛选条件：范围、关键字加上搜索栏选中的目标 / 分类 / 任务。
    fn todo_filter(&self) -> ActionFilter<'_> {
        ActionFilter::new(self.todo_scope, &self.todo_keyword)
            .in_goal(self.selected_goal)
            .in_category(self.selected_category)
            .in_task(self.todo_task)
    }

    /// 按当前筛选条件重载待办首页（重置游标与累计列表）。
    pub(crate) fn reload_todos(&mut self) -> Result<()> {
        let today = self.clock.today();
        let filter = self.todo_filter();
        let page = self
            .store
            .search_actions(today, &filter, None, TODO_PAGE_SIZE)?;
        self.todos = page.actions;
        self.todo_cursor = page.next_cursor;
        self.todo_has_more = page.has_more;
        Ok(())
    }

    /// 追加更早的一页待办；无更多页时为空操作。
    pub(crate) fn load_todo_more(&mut self) -> Result<()> {
        if !self.todo_has_more {
            return Ok(());
        }
        let today = self.clock.today();
        let cursor = self.todo_cursor;
        let filter = self.todo_filter();
        let page = self
            .store
            .search_actions(today, &filter, cursor, TODO_PAGE_SIZE)?;
        self.todos.extend(page.actions);
        self.todo_cursor = page.next_cursor;
        self.todo_has_more = page.has_more;
        Ok(())
    }

    /// 切换筛选范围并重载首页；原选中项可能已不在结果里，一并收起备注面板。
    pub(crate) fn set_todo_scope(&mut self, scope: ActionScope) -> Result<()> {
        self.todo_scope = scope;
        self.filter_menu = None;
        self.history_notice = None;
        self.selected_action = None;
        self.note_panel = None;
        self.reload_todos()
    }

    /// 更新搜索关键字并重载首页。
    pub(crate) fn set_todo_keyword(&mut self, keyword: String) -> Result<()> {
        self.todo_keyword = keyword;
        self.filter_menu = None;
        self.history_notice = None;
        self.selected_action = None;
        self.note_panel = None;
        self.reload_todos()
    }

    /// 展开 / 收起搜索栏里的筛选下拉。
    pub(crate) fn toggle_filter_menu(&mut self, menu: FilterMenu) {
        self.filter_menu = if self.filter_menu == Some(menu) {
            None
        } else {
            Some(menu)
        };
    }

    /// 按目标过滤待办：`None` 表示不限目标（同时清掉分类与任务）。
    pub(crate) fn set_goal_filter(&mut self, goal: Option<GoalId>) -> Result<()> {
        self.filter_menu = None;
        self.history_notice = None;
        self.todo_task = None;
        match goal {
            Some(goal) => self.select_goal(goal),
            None => self.select_all(),
        }
        self.close_note_panel();
        self.reload_todos()
    }

    /// 按分类过滤待办：`None` 表示该目标下的全部分类（任务过滤一并清掉）。
    pub(crate) fn set_category_filter(&mut self, category: Option<CategoryId>) -> Result<()> {
        self.filter_menu = None;
        self.history_notice = None;
        self.todo_task = None;
        match category {
            Some(category) => self.select_category(category),
            None => self.selected_category = None,
        }
        self.close_note_panel();
        self.reload_todos()
    }

    /// 按任务过滤待办：`None` 表示不限任务；选中任务时同步其所属目标与分类。
    pub(crate) fn set_task_filter(&mut self, task: Option<TaskId>) -> Result<()> {
        self.filter_menu = None;
        self.history_notice = None;
        self.todo_task = task;
        if let Some(category) = task.and_then(|task| {
            self.all_tasks
                .iter()
                .find(|candidate| candidate.id == task)
                .map(|candidate| candidate.category_id)
        }) {
            self.select_category(category);
        }
        self.close_note_panel();
        self.reload_todos()
    }

    /// 结算一条待办（完成/跳过）：就地更新列表状态并刷新今日进度。
    pub(crate) fn settle_todo(&mut self, action_id: ActionId, next: ActionStatus) -> Result<()> {
        self.store.settle_action(action_id, next)?;
        if let Some(action) = self.todos.iter_mut().find(|a| a.id == action_id) {
            action.status = next;
        }
        self.refresh_today_actions()
    }

    /// 撤销一条待办最近一次结算：就地更新列表状态并刷新今日进度。
    pub(crate) fn undo_todo(&mut self, action_id: ActionId) -> Result<()> {
        self.store.undo_last_settlement(action_id)?;
        if let Some(action) = self.todos.iter_mut().find(|a| a.id == action_id) {
            action.status = ActionStatus::Pending;
        }
        self.refresh_today_actions()
    }

    /// 只重读今日行动（不重新生成），供结算后刷新状态栏。
    fn refresh_today_actions(&mut self) -> Result<()> {
        let today = self.clock.today();
        self.today_actions = self.store.actions_on(today)?;
        Ok(())
    }

    /// 备注保存后的刷新：列表内容可能因备注关键字命中变化，状态栏也可能变。
    pub(crate) fn refresh_todo_data(&mut self) -> Result<()> {
        self.refresh_today_actions()?;
        self.reload_todos()
    }

    /// 选中一条待办，在右侧打开它的备注面板；传 `None` 收起面板。
    ///
    /// 切换选中时先丢弃上一条待办本次插入但未保存的媒体，避免留下孤儿附件。
    pub(crate) fn select_todo(
        &mut self,
        action_id: Option<ActionId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_action == action_id {
            return;
        }
        self.discard_note_panel(cx);
        let Some(action_id) = action_id else {
            return;
        };
        let Some(action) = self.todos.iter().find(|action| action.id == action_id) else {
            return;
        };
        let task = self.all_tasks.iter().find(|task| task.id == action.task_id);
        let context = note_panel::NoteContext {
            task_name: task.map(|task| task.name.clone()).unwrap_or_default(),
            task_description: task.and_then(|task| task.description.clone()),
            current_note: action.note.clone(),
        };
        let root = cx.entity();
        let store = self.store.clone();
        let panel =
            cx.new(|c| note_panel::NotePanel::new(context, action_id, store, root, window, c));
        self.selected_action = Some(action_id);
        self.note_panel = Some(panel);
    }

    /// 丢弃备注面板里本次插入但未保存的媒体，并收起面板。
    ///
    /// 换范围、改关键字、切选中都会先把旧面板的插入物删掉，避免附件目录里留下没有引用的文件。
    pub(crate) fn discard_note_panel(&mut self, cx: &mut App) {
        self.close_s3_media_dialogs();
        if let Some(panel) = self.note_panel.take() {
            panel.update(cx, |panel, _| panel.discard_inserted());
        }
        self.selected_action = None;
    }

    /// 收起右侧备注面板（媒体已由面板自己在保存/取消时处理）。
    pub(crate) fn close_note_panel(&mut self) {
        self.close_s3_media_dialogs();
        self.selected_action = None;
        self.note_panel = None;
    }

    /// 创建（或复用）待办页的搜索框，并把输入变化同步到 `todo_keyword`。
    pub(crate) fn ensure_search_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some(input) = &self.search_input {
            return input.clone();
        }
        let input = cx.new(|c| InputState::new(window, c).placeholder("搜索任务名或备注"));
        let handle = input.clone();
        cx.subscribe(&input, move |this, _, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            let keyword = handle.read(cx).value().to_string();
            if keyword == this.todo_keyword {
                return;
            }
            this.discard_note_panel(cx);
            if this.set_todo_keyword(keyword).is_ok() {
                cx.notify();
            }
        })
        .detach();
        self.search_input = Some(input.clone());
        input
    }
}

/// 手工清理后的提示文案：没有可清理项时也要明确反馈。
fn history_cleanup_notice(deleted: usize) -> String {
    if deleted == 0 {
        "没有可清理的历史待办".to_owned()
    } else {
        format!("已清理 {deleted} 条备注为空的历史待办")
    }
}
