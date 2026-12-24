//! 删除确认对话框（T014）：展示影响范围后软删除目标、分类或任务。
//!
//! 以独立 gpui 视图渲染一个居中的确认面板，展示将被波及的分类/任务数量；
//! 确认时调用 `Store` 的 `delete_goal` / `delete_category` / `delete_task`
//!（已完成的行动与结算保留），并通知根视图 `reload()`（会归一化选择）后关闭对话框。
//!
//! 任务已写过备注时不许删除：面板改为说明原因，只留「关闭」按钮。

use std::sync::Arc;

use gpui::{Context, Entity, Render, Window};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::style::{SurfaceExt, TEXT_MD, Tone, dialog_title};

use crate::app::MinActionApp;
use crate::model::{CategoryId, DeletionImpact, GoalId, TaskId};
use crate::palette::Palette;
use crate::store::Store;

/// 删除确认框要删的对象，以及文案需要的信息。
#[derive(Debug, Clone)]
pub(crate) enum DeleteSubject {
    /// 目标，附带波及的分类 / 任务数量。
    Goal { id: GoalId, impact: DeletionImpact },
    /// 分类，附带波及的任务数量。
    Category {
        id: CategoryId,
        impact: DeletionImpact,
    },
    /// 任务，附带名称与已有备注数（有备注时不允许删除）。
    Task {
        id: TaskId,
        name: String,
        notes: usize,
    },
}

impl DeleteSubject {
    /// 是否被拒绝删除：任务已写过备注，备注是用户手写的成果，删任务会一并丢历史。
    fn is_blocked(&self) -> bool {
        matches!(self, DeleteSubject::Task { notes, .. } if *notes > 0)
    }

    /// 面板正文：说清这次删除会波及什么，或为什么现在不能删。
    fn message(&self) -> String {
        match self {
            DeleteSubject::Goal { impact, .. } => format!(
                "将一并删除 {} 个分类、{} 条任务（已完成的行动与结算记录保留）。",
                impact.categories, impact.tasks
            ),
            DeleteSubject::Category { impact, .. } => format!(
                "将一并删除该分类下 {} 条任务（已完成的行动与结算记录保留）。",
                impact.tasks
            ),
            DeleteSubject::Task { name, notes: 0, .. } => {
                format!("将删除任务「{name}」（已完成的行动与结算记录保留）。")
            }
            DeleteSubject::Task { name, notes, .. } => format!(
                "任务「{name}」已有 {notes} 条待办备注，不能删除；请先在「待办」页清空这些备注。"
            ),
        }
    }
}

/// 删除确认对话框视图。
pub struct DeleteDialog {
    subject: DeleteSubject,
    store: Arc<Store>,
    root: Entity<MinActionApp>,
}

impl DeleteDialog {
    /// 构造对话框，需传入事先算好的确认对象。
    pub fn new(subject: DeleteSubject, store: Arc<Store>, root: Entity<MinActionApp>) -> Self {
        Self {
            subject,
            store,
            root,
        }
    }
}

impl Render for DeleteDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let subject = self.subject.clone();
        let store = self.store.clone();
        let root = self.root.clone();
        let blocked = subject.is_blocked();
        let p = Palette::from_cx(cx);
        div()
            .id("delete-dialog")
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .w(px(360.))
            .child(dialog_title(if blocked {
                "不能删除"
            } else {
                "删除确认"
            }))
            .child(
                div()
                    .text_size(TEXT_MD)
                    .text_color(p.text_muted2)
                    .child(subject.message()),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .justify_end()
                    .child(cancel_button(root.clone(), blocked, &p))
                    .when(!blocked, |this| {
                        this.child(confirm_button(subject, store, root, &p))
                    }),
            )
    }
}

/// 「取消」/「关闭」按钮：仅关闭对话框。
fn cancel_button(root: Entity<MinActionApp>, blocked: bool, palette: &Palette) -> impl IntoElement {
    div()
        .id("delete-cancel")
        .tone_button(palette, Tone::Neutral)
        .px_3()
        .child(if blocked { "关闭" } else { "取消" })
        .on_click(move |_ev, _window, cx| {
            root.update(cx, |root, cx| {
                root.close_dialog();
                cx.notify();
            });
        })
}

/// 「删除」按钮：执行删除后关闭。
fn confirm_button(
    subject: DeleteSubject,
    store: Arc<Store>,
    root: Entity<MinActionApp>,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .id("delete-confirm")
        .tone_button(palette, Tone::Danger)
        .px_3()
        .child("删除")
        .on_click(move |_ev, _window, cx| {
            let result = match &subject {
                DeleteSubject::Goal { id, .. } => store.delete_goal(*id).map(|_| ()),
                DeleteSubject::Category { id, .. } => store.delete_category(*id).map(|_| ()),
                DeleteSubject::Task { id, .. } => store.delete_task(*id),
            };
            if let Err(e) = result {
                tracing::error!("删除失败：{e}");
            }
            root.update(cx, |root, cx| {
                let _ = root.reload();
                root.close_dialog();
                cx.notify();
            });
        })
}

#[cfg(test)]
mod tests;
