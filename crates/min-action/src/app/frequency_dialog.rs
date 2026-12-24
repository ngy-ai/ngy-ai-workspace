//! 频率对话框（T014）：编辑任务的生成频率。
//!
//! 以独立 gpui 视图渲染一个居中面板，用户选择「每天 / 工作日 / 每 N 天 / 每周指定星期」：
//! 「每 N 天」填 N，「每周指定」勾选周一至周日（默认周一到周五）。
//! 确认时把新频率写回 [`TaskEditor`]（`TaskEditor` 保存时统一写库），然后关闭对话框。

use crate::palette::Palette;
use gpui::{App, Context, Entity, Render, Window};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::app::MinActionApp;
use crate::app::task_editor::TaskEditor;
use crate::model::{Frequency, WEEK_ORDER, Weekdays, weekday_label};

use super::style::{SurfaceExt, Tone, dialog_title, field_label};

/// 频率种类可选值，对应 [`Frequency`] 的四种形态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrequencyKind {
    /// 每天一次。
    Daily,
    /// 每个工作日。
    Workdays,
    /// 每 N 天一次。
    EveryNDays,
    /// 每周固定的几天。
    WeeklyDays,
}

impl FrequencyKind {
    /// 由当前频率推断初始选择的种类。
    fn from_frequency(f: Frequency) -> Self {
        match f {
            Frequency::Daily => FrequencyKind::Daily,
            Frequency::Workdays => FrequencyKind::Workdays,
            Frequency::EveryNDays(_) => FrequencyKind::EveryNDays,
            Frequency::WeeklyDays(_) => FrequencyKind::WeeklyDays,
        }
    }

    /// 入库用的 kind 字符串，与 `Frequency::kind` 对齐。
    fn kind_str(self) -> &'static str {
        match self {
            FrequencyKind::Daily => "daily",
            FrequencyKind::Workdays => "workdays",
            FrequencyKind::EveryNDays => "every_n_days",
            FrequencyKind::WeeklyDays => "weekly_days",
        }
    }

    /// 种类按钮上的文案。
    fn title(self) -> &'static str {
        match self {
            FrequencyKind::Daily => "每天",
            FrequencyKind::Workdays => "工作日",
            FrequencyKind::EveryNDays => "每 N 天",
            FrequencyKind::WeeklyDays => "每周指定",
        }
    }

    /// 「每 N 天」输入框的预填值。
    fn default_raw(f: Frequency) -> String {
        match f {
            Frequency::EveryNDays(d) => d.to_string(),
            Frequency::Daily | Frequency::Workdays | Frequency::WeeklyDays(_) => String::new(),
        }
    }

    /// 「每周指定」的初始勾选；其它种类沿用旧值或默认周一到周五。
    fn default_days(f: Frequency) -> Weekdays {
        match f {
            Frequency::WeeklyDays(days) => days,
            Frequency::Daily | Frequency::Workdays | Frequency::EveryNDays(_) => {
                Weekdays::workdays()
            }
        }
    }
}

/// 频率对话框视图。
pub struct FrequencyDialog {
    editor: Entity<TaskEditor>,
    root: Entity<MinActionApp>,
    kind: FrequencyKind,
    raw: Entity<InputState>,
    days: Weekdays,
    error: Option<String>,
}

impl FrequencyDialog {
    /// 构造对话框，依据当前频率预选种类并填好 N 与勾选的星期。
    pub fn new(
        editor: Entity<TaskEditor>,
        root: Entity<MinActionApp>,
        current: Frequency,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let raw = cx.new(|c| {
            InputState::new(window, c).default_value(FrequencyKind::default_raw(current).as_str())
        });
        Self {
            editor,
            root,
            kind: FrequencyKind::from_frequency(current),
            raw,
            days: FrequencyKind::default_days(current),
            error: None,
        }
    }
}

/// 由种类、原始输入文本与勾选的星期解析出 [`Frequency`]；非法输入返回可读的错误信息。
///
/// 抽成自由函数，便于在无 GPU 的测试中直接验证解析逻辑。
fn resolve_frequency(kind: FrequencyKind, raw: &str, days: Weekdays) -> Result<Frequency, String> {
    match kind {
        FrequencyKind::Daily => Ok(Frequency::Daily),
        FrequencyKind::Workdays => Ok(Frequency::Workdays),
        FrequencyKind::EveryNDays => {
            let n = raw
                .trim()
                .parse::<u16>()
                .map_err(|_| "请输入有效的天数（1 起的整数）".to_string())?;
            Frequency::from_parts("every_n_days", i64::from(n)).map_err(|e| format!("{e}"))
        }
        FrequencyKind::WeeklyDays => Ok(Frequency::WeeklyDays(days)),
    }
}

impl Render for FrequencyDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = self.editor.clone();
        let root = self.root.clone();
        let current_kind = self.kind;
        let raw_state = self.raw.clone();
        let days = self.days;
        let dialog_entity = cx.entity().clone();
        let error = self.error.clone();
        let p = Palette::from_cx(cx);

        div()
            .id("frequency-dialog")
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .w(px(360.))
            .child(dialog_title("频率"))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(kind_button(
                        dialog_entity.clone(),
                        FrequencyKind::Daily,
                        current_kind,
                        &p,
                    ))
                    .child(kind_button(
                        dialog_entity.clone(),
                        FrequencyKind::Workdays,
                        current_kind,
                        &p,
                    ))
                    .child(kind_button(
                        dialog_entity.clone(),
                        FrequencyKind::EveryNDays,
                        current_kind,
                        &p,
                    ))
                    .child(kind_button(
                        dialog_entity.clone(),
                        FrequencyKind::WeeklyDays,
                        current_kind,
                        &p,
                    )),
            )
            .when(current_kind == FrequencyKind::EveryNDays, |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(field_label("数值", &p))
                        .child(Input::new(&raw_state)),
                )
            })
            .when(current_kind == FrequencyKind::WeeklyDays, |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(field_label("星期（至少选一天）", &p))
                        .child(
                            div().flex().flex_wrap().gap_1().children(
                                WEEK_ORDER
                                    .into_iter()
                                    .map(|day| day_button(dialog_entity.clone(), day, days, &p)),
                            ),
                        ),
                )
            })
            .when_some(error, |this, e| {
                this.child(div().text_color(p.danger_fg).child(e))
            })
            .child(
                div()
                    .flex()
                    .gap_2()
                    .justify_end()
                    .child(cancel_button(root.clone(), &p))
                    .child(confirm_button(dialog_entity.clone(), editor, root, &p)),
            )
    }
}

/// 单个频率种类按钮；选中态高亮，点击切换当前种类。
fn kind_button(
    dialog: Entity<FrequencyDialog>,
    kind: FrequencyKind,
    current: FrequencyKind,
    palette: &Palette,
) -> impl IntoElement {
    let selected = kind == current;
    div()
        .id(format!("freq-kind-{}", kind.kind_str()))
        .soft_button(palette, selected)
        .child(kind.title())
        .on_click(move |_ev, _window, cx| {
            dialog.update(cx, |this, cx| {
                this.kind = kind;
                this.error = None;
                cx.notify();
            });
        })
}

/// 单个星期勾选按钮；点击切换该天，最后一天不允许取消。
fn day_button(
    dialog: Entity<FrequencyDialog>,
    day: chrono::Weekday,
    days: Weekdays,
    palette: &Palette,
) -> impl IntoElement {
    let selected = days.contains(day);
    div()
        .id(format!("freq-day-{}", day.num_days_from_monday()))
        .soft_button(palette, selected)
        .child(weekday_label(day))
        .on_click(move |_ev, _window, cx| {
            dialog.update(cx, |this, cx| {
                this.days = this.days.toggle(day);
                this.error = None;
                cx.notify();
            });
        })
}

/// 「取消」按钮：仅关闭对话框。
fn cancel_button(root: Entity<MinActionApp>, palette: &Palette) -> impl IntoElement {
    div()
        .id("freq-cancel")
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

/// 「确定」按钮：解析频率，写回编辑器后关闭。
fn confirm_button(
    dialog: Entity<FrequencyDialog>,
    editor: Entity<TaskEditor>,
    root: Entity<MinActionApp>,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .id("freq-confirm")
        .tone_button(palette, Tone::Primary)
        .px_3()
        .child("确定")
        .on_click(move |_ev, _window, cx| {
            dialog.update(cx, |this, cx| {
                let raw = this.raw.read(cx).value().to_string();
                match resolve_frequency(this.kind, &raw, this.days) {
                    Ok(freq) => {
                        editor.update(cx, |ed, cx| {
                            ed.set_frequency(freq, cx);
                            cx.notify();
                        });
                        root.update(cx, |root, cx| {
                            root.close_dialog();
                            cx.notify();
                        });
                    }
                    Err(e) => {
                        this.error = Some(e);
                        cx.notify();
                    }
                }
            });
        })
}

#[cfg(test)]
mod tests;
