//! 新建目标 / 分类 / 任务的对话框与写库逻辑。
//!
//! 沿用历史交互：先选中目标/分类作为归属，再新建下一级对象。新任务默认「每天一次」，
//! 内容与备注共用同一套 Markdown 富文本编辑器（[`rich_editor`]），建任务时就能写，
//! 之后可在任务编辑器调整频率、耗时与内容。
//!
//! 新建任务在任务页右侧就地展开，表单占满整块高度：内容编辑区吃掉剩余高度，
//! 窗口缩放 / 最大化还原时随父容器自动重算。

use std::sync::Arc;

use gpui::{App, Context, Entity, Render, Window};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::app::MinActionApp;
use crate::model::{CategoryId, Frequency, GoalId, TaskDraft};
use crate::palette::Palette;
use crate::store::Store;

use super::rich_editor::{self, RichEditor};
use super::style::{SurfaceExt, TEXT_SM, Tone, dialog_title, field_label};

/// 弹窗里内容编辑区的高度；就地创建时改为吃满剩余高度，不用这个值。
const CONTENT_HEIGHT: Pixels = px(150.);
/// 只有名称的对话框宽度。
const NAME_ONLY_WIDTH: Pixels = px(380.);
/// 带富文本内容的任务对话框宽度。
const CONTENT_WIDTH: Pixels = px(520.);

/// 新建对象及其归属：目标无归属，分类归属目标，任务归属分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CreateKind {
    Goal,
    Category { goal: Option<GoalId> },
    Task { category: Option<CategoryId> },
}

/// 新建表单的呈现方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CreatePlacement {
    /// 居中弹窗：目标与分类这类结构层对象。
    Modal,
    /// 内嵌在任务页右侧，替代任务列表。
    Inline,
}

impl CreatePlacement {
    /// 任务在任务页里就地创建，其余的走弹窗。
    pub(crate) fn of(kind: CreateKind) -> Self {
        match kind {
            CreateKind::Task { .. } => Self::Inline,
            CreateKind::Goal | CreateKind::Category { .. } => Self::Modal,
        }
    }
}

/// 新建对话框视图。
pub(crate) struct CreateDialog {
    kind: CreateKind,
    placement: CreatePlacement,
    store: Arc<Store>,
    root: Entity<MinActionApp>,
    name: Entity<InputState>,
    /// 内容编辑区：只有新建任务时才有（目标与分类只有名称）。
    description: Option<Entity<RichEditor>>,
    error: Option<String>,
}

impl CreateDialog {
    /// 构造对话框：名称输入框留空，归属随调用方传入的种类与左侧结构树的选择而定。
    pub(crate) fn new(
        kind: CreateKind,
        store: Arc<Store>,
        root: Entity<MinActionApp>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let name = cx.new(|c| InputState::new(window, c));
        let description = matches!(kind, CreateKind::Task { .. })
            .then(|| cx.new(|c| RichEditor::new(window, c, "", rich_editor::PLACEHOLDER)));
        Self {
            kind,
            placement: CreatePlacement::of(kind),
            store,
            root,
            name,
            description,
            error: None,
        }
    }
}

/// 新建表单的归属：写库用的 `kind` 与展示文案由同一处算出，两边不会各说各的。
///
/// 任务跟着左侧结构树里选中的分类走（点别的分类，归属跟着变），分类用它打开时选定的目标。
pub(crate) fn resolve_scope(kind: CreateKind, root: &MinActionApp) -> (CreateKind, String) {
    match kind {
        CreateKind::Goal => (CreateKind::Goal, "新建目标".to_owned()),
        CreateKind::Category { goal } => {
            let label = goal
                .and_then(|id| root.all_goals.iter().find(|candidate| candidate.id == id))
                .map(|goal| format!("归属：{}", goal.name))
                .unwrap_or_else(|| "请先创建目标".to_owned());
            (CreateKind::Category { goal }, label)
        }
        CreateKind::Task { .. } => {
            let category = root.selected_category;
            let label = category
                .and_then(|id| {
                    root.all_categories
                        .iter()
                        .find(|candidate| candidate.id == id)
                })
                .map(|category| format!("归属：{}", category.name))
                .unwrap_or_else(|| "请先创建目标与分类".to_owned());
            (CreateKind::Task { category }, label)
        }
    }
}

impl Render for CreateDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name_state = self.name.clone();
        let store = self.store.clone();
        let root = self.root.clone();
        let dialog = cx.entity().clone();
        let (kind, scope) = {
            let app = self.root.read(cx);
            resolve_scope(self.kind, app)
        };
        let title = match kind {
            CreateKind::Goal => "新建目标",
            CreateKind::Category { .. } => "新建分类",
            CreateKind::Task { .. } => "新建任务",
        };
        let error = self.error.clone();
        let p = Palette::from_cx(cx);
        let has_content = self.description.is_some();
        let content = self
            .description
            .as_ref()
            .map(|editor| (editor.read(cx).state(), editor.clone()));
        let placement = self.placement;
        // 弹窗里编辑区给固定高度；就地创建时交给下面的 flex 撑满剩余空间。
        let editor_height = matches!(placement, CreatePlacement::Modal).then_some(CONTENT_HEIGHT);

        let form = div()
            .id("create-dialog")
            .flex()
            .flex_col()
            .gap_3()
            .child(dialog_title(title))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    // 内容编辑区吃掉剩余高度，所以这一块要能被压缩。
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(p.text_muted)
                            .child(scope),
                    )
                    .child(field_label("名称", &p))
                    .child(Input::new(&name_state))
                    .when_some(content, |this, (state, editor)| {
                        this.child(field_label("内容", &p))
                            .child(rich_editor::editor_box(
                                &p,
                                &state,
                                editor,
                                editor_height,
                                Vec::new(),
                            ))
                    }),
            )
            .when_some(error, |this, msg| {
                this.child(div().text_color(p.danger_fg).child(msg))
            })
            .child(
                div()
                    .flex()
                    .gap_2()
                    .justify_end()
                    .child(cancel_button(root.clone(), &p))
                    .child(confirm_button(dialog, kind, name_state, store, root, &p)),
            );
        // 弹窗按内容定宽；内嵌时铺满任务页右侧整块（含高度），并自带卡片边框。
        match placement {
            CreatePlacement::Modal => form
                .w(if has_content {
                    CONTENT_WIDTH
                } else {
                    NAME_ONLY_WIDTH
                })
                .p_4(),
            CreatePlacement::Inline => form
                .w_full()
                .flex_1()
                .min_h(px(0.))
                .min_w(px(0.))
                .p_4()
                .surface_card(&p),
        }
    }
}

/// 「取消」按钮：仅关闭对话框。
fn cancel_button(root: Entity<MinActionApp>, palette: &Palette) -> impl IntoElement {
    div()
        .id("create-cancel")
        .tone_button(palette, Tone::Neutral)
        .px_3()
        .child("取消")
        .on_click(move |_ev, _window, cx| {
            root.update(cx, |root, cx| {
                root.close_dialog();
                cx.notify();
            });
        })
}

/// 「确定」按钮：写库成功后重载并关闭；失败留在对话框内显示原因。
fn confirm_button(
    dialog: Entity<CreateDialog>,
    kind: CreateKind,
    name_state: Entity<InputState>,
    store: Arc<Store>,
    root: Entity<MinActionApp>,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .id("create-confirm")
        .tone_button(palette, Tone::Primary)
        .px_3()
        .child("确定")
        .on_click(move |_ev, _window, cx| {
            let name = name_state.read(cx).value().trim().to_owned();
            if name.is_empty() {
                dialog.update(cx, |this, cx| {
                    this.error = Some("名称不能为空".to_owned());
                    cx.notify();
                });
                return;
            }
            let description = dialog
                .read(cx)
                .description
                .as_ref()
                .map(|editor| editor.read(cx).value(cx))
                .unwrap_or_default();
            match create_entity(&store, kind, &name, &description) {
                Ok(()) => root.update(cx, |root, cx| {
                    let _ = root.reload();
                    root.close_dialog();
                    cx.notify();
                }),
                Err(e) => dialog.update(cx, |this, cx| {
                    this.error = Some(e);
                    cx.notify();
                }),
            }
        })
}

/// 按层级写入数据层；无归属时给出可执行的提示而不是静默失败。
///
/// `description` 只在新建任务时使用，空白内容等价于「没有内容」。
pub(crate) fn create_entity(
    store: &Store,
    kind: CreateKind,
    name: &str,
    description: &str,
) -> Result<(), String> {
    match kind {
        CreateKind::Goal => store
            .create_goal(name, None)
            .map(|_| ())
            .map_err(|e| e.to_string()),
        CreateKind::Category { goal: Some(goal) } => store
            .create_category(goal, name)
            .map(|_| ())
            .map_err(|e| e.to_string()),
        CreateKind::Category { goal: None } => Err("请先创建目标，再添加分类".to_owned()),
        CreateKind::Task {
            category: Some(category),
        } => {
            let description = description.trim();
            store
                .create_task(
                    category,
                    TaskDraft {
                        name: name.to_owned(),
                        frequency: Frequency::Daily,
                        estimated_minutes: None,
                        description: (!description.is_empty()).then(|| description.to_owned()),
                    },
                )
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        CreateKind::Task { category: None } => Err("请先选择分类，再添加任务".to_owned()),
    }
}

#[cfg(test)]
mod tests;
