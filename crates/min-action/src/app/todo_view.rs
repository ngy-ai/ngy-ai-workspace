//! 待办页（018）：上方搜索与范围筛选，下方左侧列表 / 右侧备注面板。
//!
//! 列表数据来自 `MinActionApp::todos`（按范围与关键字分页查询），点一行即在右侧打开该行动
//! 的备注面板；行内的完成 / 跳过 / 撤销经 `settle_todo` / `undo_todo` 就地更新状态。

use gpui::{ClickEvent, Entity, Window, deferred, px};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::app::{Divider, FilterMenu, MinActionApp, divider};
use crate::model::{Action, ActionId, ActionScope, ActionStatus, CategoryId, GoalId, TaskId};
use crate::palette::Palette;

use super::style::{GAP_SM, SurfaceExt, TEXT_MD, TEXT_XS, Tone, empty_state};

/// 渲染整页：顶部搜索栏 + 下方左右两栏（中间的分隔条可拖动）。
pub(crate) fn render(
    entity: Entity<MinActionApp>,
    app: &MinActionApp,
    search_input: &Entity<InputState>,
) -> impl IntoElement {
    div()
        .id("todos")
        .flex()
        .flex_col()
        .gap_3()
        .h_full()
        .min_h(px(0.))
        .child(search_bar(entity.clone(), app, search_input))
        .child(
            div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .child(list_column(entity.clone(), app))
                .child(divider::resize_handle(
                    Divider::TodoList,
                    &app.palette,
                    entity,
                    MinActionApp::begin_todo_list_resize,
                    MinActionApp::drag_todo_list_resize,
                    MinActionApp::end_todo_list_resize,
                ))
                .child(note_column(app)),
        )
}

/// 搜索栏：第一行关键字输入框，第二行目标 / 分类 / 任务过滤与范围切换（默认今日）。
///
/// 输入框会占满整行，和按钮挤在同一行会把按钮顶出窗口，所以筛选项单独一行。
fn search_bar(
    entity: Entity<MinActionApp>,
    app: &MinActionApp,
    search_input: &Entity<InputState>,
) -> impl IntoElement {
    let palette = app.palette;
    div()
        .id("todo-search")
        .relative()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().w_full().child(Input::new(search_input)))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(goal_filter(entity.clone(), app))
                .child(category_filter(entity.clone(), app))
                .child(task_filter(entity.clone(), app))
                .children(
                    [ActionScope::Today, ActionScope::History, ActionScope::All]
                        .into_iter()
                        .map(|scope| scope_button(entity.clone(), scope, app.todo_scope, &palette)),
                ),
        )
}

/// 目标过滤：按钮显示当前目标，展开后列出「全部目标」与各个目标。
fn goal_filter(entity: Entity<MinActionApp>, app: &MinActionApp) -> impl IntoElement {
    let palette = app.palette;
    let selected = app.selected_goal;
    let label = selected
        .and_then(|id| app.all_goals.iter().find(|goal| goal.id == id))
        .map(|goal| format!("目标：{}", goal.name))
        .unwrap_or_else(|| "目标：全部".to_owned());
    let mut items = vec![
        filter_item(
            "todo-goal-all".to_owned(),
            "全部目标".to_owned(),
            selected.is_none(),
            &palette,
            pick_goal(entity.clone(), None),
        )
        .into_any_element(),
    ];
    items.extend(app.all_goals.iter().map(|goal| {
        filter_item(
            format!("todo-goal-{}", goal.id.0),
            goal.name.clone(),
            selected == Some(goal.id),
            &palette,
            pick_goal(entity.clone(), Some(goal.id)),
        )
        .into_any_element()
    }));
    filter_dropdown(
        "todo-goal-filter",
        label,
        app.filter_menu == Some(FilterMenu::Goal),
        &palette,
        toggle_filter(entity, FilterMenu::Goal),
        items,
    )
}

/// 分类过滤：展开后列出「全部分类」与各个分类；多目标时带上级目标名。
fn category_filter(entity: Entity<MinActionApp>, app: &MinActionApp) -> impl IntoElement {
    let palette = app.palette;
    let selected = app.selected_category;
    let label = selected
        .and_then(|id| app.all_categories.iter().find(|category| category.id == id))
        .map(|category| format!("分类：{}", category.name))
        .unwrap_or_else(|| "分类：全部".to_owned());
    let show_goal = app.all_goals.len() > 1;
    let mut items = vec![
        filter_item(
            "todo-category-all".to_owned(),
            "全部分类".to_owned(),
            selected.is_none(),
            &palette,
            pick_category(entity.clone(), None),
        )
        .into_any_element(),
    ];
    items.extend(app.all_categories.iter().map(|category| {
        let goal_name = app
            .all_goals
            .iter()
            .find(|goal| goal.id == category.goal_id)
            .map(|goal| goal.name.clone())
            .unwrap_or_default();
        let label = if show_goal {
            format!("{goal_name} / {}", category.name)
        } else {
            category.name.clone()
        };
        filter_item(
            format!("todo-category-{}", category.id.0),
            label,
            selected == Some(category.id),
            &palette,
            pick_category(entity.clone(), Some(category.id)),
        )
        .into_any_element()
    }));
    filter_dropdown(
        "todo-category-filter",
        label,
        app.filter_menu == Some(FilterMenu::Category),
        &palette,
        toggle_filter(entity, FilterMenu::Category),
        items,
    )
}

/// 任务过滤：展开后列出全部任务；选中某个任务时同时收敛到它所属的目标与分类。
fn task_filter(entity: Entity<MinActionApp>, app: &MinActionApp) -> impl IntoElement {
    let palette = app.palette;
    let selected = app.todo_task;
    let label = selected
        .and_then(|id| app.all_tasks.iter().find(|task| task.id == id))
        .map(|task| format!("任务：{}", task.name))
        .unwrap_or_else(|| "任务：全部".to_owned());
    let mut items = vec![
        filter_item(
            "todo-task-all".to_owned(),
            "全部任务".to_owned(),
            selected.is_none(),
            &palette,
            pick_task(entity.clone(), None),
        )
        .into_any_element(),
    ];
    items.extend(app.all_tasks.iter().map(|task| {
        filter_item(
            format!("todo-task-{}", task.id.0),
            task.name.clone(),
            selected == Some(task.id),
            &palette,
            pick_task(entity.clone(), Some(task.id)),
        )
        .into_any_element()
    }));
    filter_dropdown(
        "todo-task-filter",
        label,
        app.filter_menu == Some(FilterMenu::Task),
        &palette,
        toggle_filter(entity, FilterMenu::Task),
        items,
    )
}

/// 筛选按钮 + 展开的选项浮层；浮层用 `deferred` 画在列表之上。
fn filter_dropdown(
    id: &'static str,
    label: String,
    open: bool,
    palette: &Palette,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    items: Vec<AnyElement>,
) -> Div {
    let trigger = div()
        .id(id)
        .soft_button(palette, false)
        // 任务名可能很长（例如一条链接），按宽度截断，别把后面的范围按钮挤出窗口。
        .max_w(px(220.))
        .truncate()
        .when(open, |this| {
            this.bg(palette.selected).text_color(palette.text)
        })
        .child(label)
        .on_click(on_toggle);
    div().relative().child(trigger).when(open, |this| {
        this.child(deferred(
            div()
                .id(format!("{id}-menu"))
                .absolute()
                .top(px(32.))
                .left(px(0.))
                .w(px(220.))
                .max_h(px(260.))
                .overflow_y_scroll()
                .p_1()
                .flex()
                .flex_col()
                .gap_1()
                .surface_card(palette)
                .shadow_lg()
                .children(items),
        ))
    })
}

/// 筛选浮层里的一行：选中项用选中底色标出。
fn filter_item(
    id: String,
    label: String,
    selected: bool,
    palette: &Palette,
    handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .soft_button(palette, false)
        .truncate()
        .when(selected, |this| {
            this.bg(palette.selected).text_color(palette.text)
        })
        .child(label)
        .on_click(handler)
}

/// 点击筛选按钮：展开 / 收起对应下拉。
fn toggle_filter(
    entity: Entity<MinActionApp>,
    menu: FilterMenu,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_ev, _window, cx| {
        entity.update(cx, |root, cx| {
            root.toggle_filter_menu(menu);
            cx.notify();
        });
    }
}

/// 选择目标：收起备注面板后按新目标重载列表。
fn pick_goal(
    entity: Entity<MinActionApp>,
    goal: Option<GoalId>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_ev, _window, cx| {
        entity.update(cx, |root, cx| {
            root.discard_note_panel(cx);
            if let Err(error) = root.set_goal_filter(goal) {
                tracing::error!("按目标过滤待办失败：{error:#}");
            }
            cx.notify();
        });
    }
}

/// 选择分类：收起备注面板后按新分类重载列表。
fn pick_category(
    entity: Entity<MinActionApp>,
    category: Option<CategoryId>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_ev, _window, cx| {
        entity.update(cx, |root, cx| {
            root.discard_note_panel(cx);
            if let Err(error) = root.set_category_filter(category) {
                tracing::error!("按分类过滤待办失败：{error:#}");
            }
            cx.notify();
        });
    }
}

/// 选择任务：收起备注面板后按新任务重载列表。
fn pick_task(
    entity: Entity<MinActionApp>,
    task: Option<TaskId>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_ev, _window, cx| {
        entity.update(cx, |root, cx| {
            root.discard_note_panel(cx);
            if let Err(error) = root.set_task_filter(task) {
                tracing::error!("按任务过滤待办失败：{error:#}");
            }
            cx.notify();
        });
    }
}

/// 范围按钮：当前范围高亮。
fn scope_button(
    entity: Entity<MinActionApp>,
    scope: ActionScope,
    current: ActionScope,
    palette: &Palette,
) -> impl IntoElement {
    let active = scope == current;
    let button = div()
        .id(format!("todo-scope-{}", scope.as_str()))
        .soft_button(palette, active);
    // 选中的范围要一眼看出来：用结构树同款的选中底色，而不是很淡的页签底色。
    let button = if active {
        button.bg(palette.selected).text_color(palette.text)
    } else {
        button
    };
    button.child(scope.label()).on_click(
        move |_ev: &ClickEvent, _window: &mut Window, cx: &mut App| {
            entity.update(cx, |root, cx| {
                root.discard_note_panel(cx);
                let _ = root.set_todo_scope(scope);
                cx.notify();
            });
        },
    )
}

/// 左栏：条数 + 可滚动的待办列表 + 「加载更多」。
fn list_column(entity: Entity<MinActionApp>, app: &MinActionApp) -> impl IntoElement {
    let palette = app.palette;
    let selected = app.selected_action;
    let rows: Vec<(Action, String)> = app
        .todos
        .iter()
        .map(|action| {
            let name = app
                .all_tasks
                .iter()
                .find(|task| task.id == action.task_id)
                .map(|task| task.name.clone())
                .unwrap_or_else(|| "（未知任务）".to_string());
            (action.clone(), name)
        })
        .collect();
    let is_empty = rows.is_empty();
    let show_date = app.todo_scope != ActionScope::Today;

    div()
        .id("todo-list")
        .flex()
        .flex_col()
        .gap_2()
        .w(px(app.todo_list_width))
        .h_full()
        .min_h(px(0.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().section_title(&palette).child("待办列表"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(TEXT_XS)
                                .text_color(palette.text_muted)
                                .child(format!("{} 条", app.todos.len())),
                        )
                        .when(app.todo_scope == ActionScope::History, |this| {
                            this.child(cleanup_history_button(entity.clone(), &palette))
                        }),
                ),
        )
        .when(app.todo_scope == ActionScope::History, |this| {
            this.when_some(app.history_notice.clone(), |this, notice| {
                this.child(
                    div()
                        .id("todo-cleanup-notice")
                        .test_support()
                        .text_size(TEXT_XS)
                        .text_color(palette.text_muted)
                        .child(notice),
                )
            })
        })
        .child(
            div()
                .id("todo-list-scroll")
                .flex()
                .flex_col()
                .gap_2()
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .when(is_empty, |this| {
                    this.child(empty_state(
                        "没有匹配的待办",
                        "换个范围或关键字试试，或先去「任务」页添加任务。",
                        &palette,
                    ))
                })
                .children(rows.into_iter().map(|(action, name)| {
                    let is_selected = selected == Some(action.id);
                    todo_row(
                        entity.clone(),
                        action,
                        name,
                        show_date,
                        is_selected,
                        &palette,
                    )
                }))
                .when(app.todo_has_more, |this| {
                    this.child(load_more_button(entity.clone(), &palette))
                }),
        )
}

/// 单行：任务名（非今日范围带日期）+ 状态徽标 + 备注/完成/跳过/撤销操作，点击整行选中。
fn todo_row(
    entity: Entity<MinActionApp>,
    action: Action,
    name: String,
    show_date: bool,
    is_selected: bool,
    palette: &Palette,
) -> impl IntoElement {
    let action_id = action.id;
    let has_note = action.note.is_some();
    let date = action.on_date.format("%Y-%m-%d").to_string();
    let select_entity = entity.clone();
    let status_label = status_text(action.status);
    let badge_color = match action.status {
        ActionStatus::Done => palette.success_fg,
        ActionStatus::Skipped | ActionStatus::Deferred | ActionStatus::Expired => {
            palette.warning_fg
        }
        ActionStatus::Pending => palette.text_muted2,
    };
    div()
        .id(format!("todo-row-{}", action_id.0))
        .list_card(palette)
        .when(is_selected, |this| this.border_color(palette.accent))
        .flex()
        .flex_col()
        .gap(GAP_SM)
        .px_3()
        .py_2()
        .cursor_pointer()
        .on_click(move |_ev: &ClickEvent, window: &mut Window, cx: &mut App| {
            select_entity.update(cx, |root, cx| {
                root.select_todo(Some(action_id), window, cx);
                cx.notify();
            });
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    // 列表可以拖窄，过长的任务名按宽度截断，不把状态徽标挤出去。
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(TEXT_MD)
                        .font_weight(FontWeight::MEDIUM)
                        .child(name),
                )
                .child(
                    div()
                        .badge(palette)
                        .text_color(badge_color)
                        .child(status_label),
                )
                .when(has_note, |this| {
                    this.child(div().badge(palette).child("有备注"))
                })
                .when(show_date, |this| {
                    this.child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(palette.text_muted)
                            .child(date),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .when(action.status.is_settled(), |this| {
                    this.child(undo_button(entity.clone(), action_id, palette))
                })
                .when(action.status == ActionStatus::Pending, |this| {
                    this.child(action_button(
                        "todo-done",
                        "完成",
                        Tone::Primary,
                        entity.clone(),
                        action_id,
                        ActionStatus::Done,
                        palette,
                    ))
                    .child(action_button(
                        "todo-skip",
                        "跳过",
                        Tone::Neutral,
                        entity.clone(),
                        action_id,
                        ActionStatus::Skipped,
                        palette,
                    ))
                }),
        )
}

/// 右栏：选中待办时展示备注面板，否则给一句可执行的提示。
fn note_column(app: &MinActionApp) -> impl IntoElement {
    let palette = app.palette;
    div()
        .id("todo-note")
        .flex()
        .flex_col()
        .flex_1()
        .h_full()
        .min_w(px(0.))
        .min_h(px(0.))
        .when_some(app.note_panel.clone(), |this, panel| this.child(panel))
        .when(app.note_panel.is_none(), |this| {
            this.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .surface_card(&palette)
                    .child(empty_state(
                        "还没有选中待办",
                        "点左侧任意一条待办，这里就是它的备注与预览。",
                        &palette,
                    )),
            )
        })
}

/// 把行动状态映射成中文标签。
fn status_text(status: ActionStatus) -> &'static str {
    match status {
        ActionStatus::Pending => "待完成",
        ActionStatus::Done => "已完成",
        ActionStatus::Skipped => "已跳过",
        ActionStatus::Deferred => "已顺延",
        ActionStatus::Expired => "已过期",
    }
}

/// 完成/跳过按钮：点击经 `settle_todo` 结算并刷新。
fn action_button(
    id: &'static str,
    label: &'static str,
    tone: Tone,
    entity: Entity<MinActionApp>,
    action_id: ActionId,
    next: ActionStatus,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .id(format!("{id}-{}", action_id.0))
        .tone_button(palette, tone)
        .child(label)
        .on_click(
            move |_ev: &ClickEvent, _window: &mut Window, cx: &mut App| {
                entity.update(cx, |root, cx| {
                    let _ = root.settle_todo(action_id, next);
                    cx.notify();
                });
            },
        )
}

/// 撤销按钮：回滚最近一次结算并刷新。
fn undo_button(
    entity: Entity<MinActionApp>,
    action_id: ActionId,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .id(format!("todo-undo-{}", action_id.0))
        .tone_button(palette, Tone::Accent)
        .child("撤销")
        .on_click(
            move |_ev: &ClickEvent, _window: &mut Window, cx: &mut App| {
                entity.update(cx, |root, cx| {
                    let _ = root.undo_todo(action_id);
                    cx.notify();
                });
            },
        )
}

/// 「加载更多」按钮：追加更早的一页待办。
fn load_more_button(entity: Entity<MinActionApp>, palette: &Palette) -> impl IntoElement {
    div()
        .id("todo-more")
        .tone_button(palette, Tone::Neutral)
        .mt_1()
        .child("加载更多")
        .on_click(
            move |_ev: &ClickEvent, _window: &mut Window, cx: &mut App| {
                entity.update(cx, |root, cx| {
                    let _ = root.load_todo_more();
                    cx.notify();
                });
            },
        )
}

/// 「清理空白历史」按钮：立即删除今天之前、备注为空且未完成的待办。
fn cleanup_history_button(entity: Entity<MinActionApp>, palette: &Palette) -> impl IntoElement {
    div()
        .id("todo-cleanup-history")
        .test_support()
        .role(Role::Button)
        .aria_label("清理空白历史待办")
        .tone_button(palette, Tone::Neutral)
        .child("清理空白历史")
        .on_click(
            move |_ev: &ClickEvent, _window: &mut Window, cx: &mut App| {
                entity.update(cx, |root, cx| {
                    if let Err(error) = root.cleanup_history_now(cx) {
                        tracing::error!("手工清理历史待办失败：{error:#}");
                        root.history_notice = Some(format!("清理失败：{error}"));
                    }
                    cx.notify();
                });
            },
        )
}
