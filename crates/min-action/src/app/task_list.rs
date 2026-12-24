//! 任务页内容：任务卡片列表，以及卡片右侧的删除入口。
//!
//! 点卡片打开该任务的内容编辑器；点「删除」走删除确认对话框。任务已写过待办备注时
//! 对话框只说明不能删除的原因（见 `DeleteSubject::is_blocked`）。

use gpui::{Entity, px};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::model::TaskId;
use crate::palette::Palette;

use super::style::{GAP_SM, GAP_XS, SurfaceExt, TEXT_MD, TEXT_XS, Tone, empty_state};
use super::{MinActionApp, task_editor};

impl MinActionApp {
    /// 渲染任务页内容：右侧被「添加 / 编辑」表单占用时交给表单，否则列任务卡片。
    pub(crate) fn render_task_list(&self, entity: Entity<Self>) -> AnyElement {
        // 表单铺满右侧整块（宽与高都算）：占住剩余高度，表单自己按列分配，
        // 窗口缩放 / 最大化还原时跟着重算。
        if let Some(form) = &self.creating {
            return div()
                .id("task-create")
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.))
                .min_w(px(0.))
                .child(form.clone())
                .into_any_element();
        }
        if let Some(editor) = &self.editing {
            return div()
                .id("task-edit")
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.))
                .min_w(px(0.))
                .child(editor.clone())
                .into_any_element();
        }
        let tasks = self.filtered_tasks();
        let is_empty = tasks.is_empty();
        let palette = self.palette;
        div()
            .flex()
            .flex_col()
            .gap(GAP_SM)
            .when(is_empty, |this| {
                this.child(empty_state(
                    "这里还没有任务",
                    "用顶部「编辑 → 添加任务」创建第一个任务。",
                    &palette,
                ))
            })
            .children(tasks.into_iter().map(move |task| {
                let entity = entity.clone();
                let task_id = task.id;
                let name = task.name.clone();
                let frequency = task.frequency.label();
                let minutes = task.estimated_minutes;
                let category = self
                    .all_categories
                    .iter()
                    .find(|category| category.id == task.category_id)
                    .map(|category| category.name.clone())
                    .unwrap_or_default();
                div()
                    .id(format!("task-{}", task_id.0))
                    .list_card(&palette)
                    .flex()
                    .items_center()
                    .gap(GAP_SM)
                    .px_3()
                    .py_2()
                    .cursor_pointer()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(GAP_XS)
                            .child(
                                div()
                                    .truncate()
                                    .text_size(TEXT_MD)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(name),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(GAP_SM)
                                    .text_size(TEXT_XS)
                                    .text_color(palette.text_muted)
                                    .child(frequency)
                                    .when_some(minutes, |this, m| {
                                        this.child(format!("约 {m} 分钟"))
                                    })
                                    .when(!category.is_empty(), |this| this.child(category)),
                            ),
                    )
                    .child(delete_task_button(entity.clone(), task_id, &palette))
                    .on_click(move |_ev, window, cx| {
                        open_editor(entity.clone(), task_id, window, cx);
                    })
            }))
            .into_any_element()
    }
}

/// 打开任务内容编辑器：右侧整块换成编辑器，手上开着的添加表单先收起。
fn open_editor(entity: Entity<MinActionApp>, task_id: TaskId, window: &mut Window, cx: &mut App) {
    let store = entity.read(cx).store.clone();
    let editor = cx.new(|c| {
        let task_model = store
            .all_tasks()
            .ok()
            .and_then(|tasks| tasks.into_iter().find(|task| task.id == task_id))
            .expect("任务应存在");
        task_editor::TaskEditor::new(&task_model, store, entity.clone(), window, c)
    });
    entity.update(cx, |root, cx| {
        root.creating = None;
        root.editing = Some(editor);
        cx.notify();
    });
}

/// 任务卡片右侧的「删除」按钮：打开删除确认框（有备注时说明为何不能删）。
///
/// 卡片自身的点击是「打开任务内容」，这里先断掉事件冒泡，否则一次点击会既开确认框又开编辑器。
fn delete_task_button(
    entity: Entity<MinActionApp>,
    task_id: TaskId,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .id(format!("task-delete-{}", task_id.0))
        .tone_button(palette, Tone::Danger)
        .child("删除")
        .on_click(move |_ev, _window, cx| {
            cx.stop_propagation();
            let root = entity.clone();
            entity.update(cx, |app, cx| app.open_task_delete(task_id, root, cx));
        })
}
