//! 结构树对话框开启逻辑（重命名/删除/频率/配置/重置/新建）。
//!
//! 这些 `MinActionApp` 方法把对应子对话框挂到根视图的 `dialog` 槽位；数据写回仍由子对话框自身完成。

use gpui_kit::*;

use super::delete_dialog::{self, DeleteSubject};
use super::note_panel::NotePanel;
use super::s3_media_dialog;
use super::task_editor::TaskEditor;
use super::{
    MinActionApp, StructDialog, TodoTab, config_dialog, create_dialog, frequency_dialog,
    reset_dialog,
};
use crate::model::{ActionId, Frequency, MediaKind, TaskId};

impl MinActionApp {
    /// 打开统一配置窗口：定位到指定 Tab。
    pub(crate) fn open_config(
        &mut self,
        tab: config_dialog::ConfigTab,
        root: Entity<MinActionApp>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let dialog = cx.new(|c| {
            config_dialog::ConfigDialog::new(
                tab,
                self.store.clone(),
                self.bootstrap.clone(),
                root.clone(),
                window,
                c,
            )
        });
        self.dialog = Some(StructDialog::Config(dialog));
        cx.notify(root.entity_id());
    }

    /// 打开新建表单：任务内嵌到任务页右侧，目标与分类仍用居中弹窗。
    ///
    /// 表单的归属取自左侧结构树，打开前先把树上的选中同步成同一个对象，
    /// 右侧「归属：」和左侧高亮从一开始就指向同一处。
    pub(crate) fn open_create(
        &mut self,
        kind: create_dialog::CreateKind,
        root: Entity<MinActionApp>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let dialog = cx.new(|c| {
            create_dialog::CreateDialog::new(kind, self.store.clone(), root.clone(), window, c)
        });
        match create_dialog::CreatePlacement::of(kind) {
            create_dialog::CreatePlacement::Inline => {
                // 任务不弹窗：切到任务页，右侧列表整块换成添加表单。
                if let create_dialog::CreateKind::Task {
                    category: Some(category),
                } = kind
                {
                    self.select_category(category);
                }
                self.tab = TodoTab::Tasks;
                self.editing = None;
                self.creating = Some(dialog);
            }
            create_dialog::CreatePlacement::Modal => {
                if let create_dialog::CreateKind::Category { goal: Some(goal) } = kind {
                    self.select_goal(goal);
                }
                self.dialog = Some(StructDialog::Create(dialog));
            }
        }
        cx.notify(root.entity_id());
    }

    /// 打开频率编辑对话框：依据当前频率预选种类，构造对话框实体并挂到根视图。
    pub(crate) fn open_frequency_dialog(
        &mut self,
        root: Entity<MinActionApp>,
        editor: Entity<TaskEditor>,
        current: Frequency,
        window: &mut Window,
        cx: &mut App,
    ) {
        let dialog = cx.new(|c| {
            frequency_dialog::FrequencyDialog::new(editor, root.clone(), current, window, c)
        });
        self.dialog = Some(StructDialog::Frequency(dialog));
        cx.notify(root.entity_id());
    }

    /// 打开重置复习进度对话框：依据任务名构造确认面板挂在根视图。
    pub(crate) fn open_reset_dialog(
        &mut self,
        root: Entity<MinActionApp>,
        task_id: TaskId,
        _window: &mut Window,
        cx: &mut App,
    ) {
        let task_name = self
            .store
            .task(task_id)
            .map(|task| task.name)
            .unwrap_or_default();
        let dialog = cx.new(|_c| {
            reset_dialog::ResetDialog::new(task_id, task_name, self.store.clone(), root.clone())
        });
        self.dialog = Some(StructDialog::Reset(dialog));
        cx.notify(root.entity_id());
    }

    /// 打开删除确认对话框：对象、影响范围与拒绝理由由调用方算好。
    pub(crate) fn open_delete(
        &mut self,
        subject: DeleteSubject,
        root: Entity<MinActionApp>,
        cx: &mut App,
    ) {
        let dialog = cx
            .new(|_c| delete_dialog::DeleteDialog::new(subject, self.store.clone(), root.clone()));
        self.dialog = Some(StructDialog::Delete(dialog));
        cx.notify(root.entity_id());
    }

    /// 打开任务删除确认：先读已有备注数，有备注时对话框只说明为什么不能删。
    pub(crate) fn open_task_delete(
        &mut self,
        task_id: TaskId,
        root: Entity<MinActionApp>,
        cx: &mut App,
    ) {
        let Some(name) = self
            .all_tasks
            .iter()
            .find(|task| task.id == task_id)
            .map(|task| task.name.clone())
        else {
            return;
        };
        let notes = match self.store.task_note_count(task_id) {
            Ok(notes) => notes,
            Err(error) => {
                tracing::error!("读取任务备注数失败：{error}");
                return;
            }
        };
        self.open_delete(
            DeleteSubject::Task {
                id: task_id,
                name,
                notes,
            },
            root,
            cx,
        );
    }

    /// 打开 S3 媒体选择对话框：选中后由对话框把媒体插回指定备注面板。
    pub(crate) fn open_s3_media_dialog(
        &mut self,
        panel: WeakEntity<NotePanel>,
        action_id: ActionId,
        kind: MediaKind,
        window: &mut Window,
        cx: &mut Context<MinActionApp>,
    ) {
        let store = self.store.clone();
        let root = cx.entity();
        let dialog = cx.new(|c| {
            s3_media_dialog::S3MediaDialog::new(panel, action_id, kind, store, root, window, c)
        });
        self.dialog = Some(StructDialog::S3Media(dialog));
        cx.notify();
    }
}
