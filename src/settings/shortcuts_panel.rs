//! 设置页里的快捷键面板：列出命令、录制新组合键、校验冲突与恢复默认。
//!
//! 录制对话框打开期间，用应用级按键拦截器先于普通键位动作拿到按键；这样即使
//! 新组合键正好是现有快捷键，也不会先触发旧命令。对话框关闭、点击遮罩或按 Esc
//! 都会释放拦截器，不会让设置页离开后仍在后台吞按键。

use std::collections::BTreeMap;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogEntrance, DialogFooter},
    h_flex,
    kbd::Kbd,
    notification::Notification,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::shortcuts::{self, Shortcut, ShortcutId, ShortcutScope, ShortcutSettings};

struct ShortcutCapture {
    id: ShortcutId,
    recorder: Entity<ShortcutRecorder>,
    _subscription: Subscription,
}

pub(super) struct ShortcutSettingsPanel {
    capture: Option<ShortcutCapture>,
    /// 每条命令对应的快捷键按钮焦点；关闭录制框时回到原按钮。
    focus_handles: BTreeMap<ShortcutId, FocusHandle>,
}

impl ShortcutSettingsPanel {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        cx.observe_global::<ShortcutSettings>(|_, cx| cx.notify())
            .detach();
        cx.observe_global::<gpui_kit::base::Theme>(|_, cx| cx.notify())
            .detach();
        let focus_handles = ShortcutId::ALL
            .into_iter()
            .map(|id| (id, cx.focus_handle().tab_stop(true)))
            .collect();
        Self {
            capture: None,
            focus_handles,
        }
    }

    fn begin_capture(&mut self, id: ShortcutId, window: &mut Window, cx: &mut Context<Self>) {
        // 重开录制时先丢掉旧拦截器，避免同时存在两个订阅。
        self.capture = None;
        if let Some(handle) = self.focus_handles.get(&id) {
            handle.focus(window, cx);
        }

        let recorder = cx.new(|cx| ShortcutRecorder::new(id, cx));
        let capture_window = window.window_handle();
        let weak_panel = cx.entity().downgrade();
        let subscription = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != capture_window {
                return;
            }
            let Some(panel) = weak_panel.upgrade() else {
                return;
            };
            let handled = panel.update(cx, |panel, cx| {
                panel.capture_key(&event.keystroke, window, cx)
            });
            if handled {
                cx.stop_propagation();
            }
        });

        self.capture = Some(ShortcutCapture {
            id,
            recorder: recorder.clone(),
            _subscription: subscription,
        });

        let has_binding = shortcuts::binding(cx, id).is_some();
        let title = format!("设置快捷键 · {}", id.label());
        let weak_cancel = cx.entity().downgrade();
        let weak_clear = cx.entity().downgrade();
        let weak_close = cx.entity().downgrade();

        window.open_dialog(cx, move |dialog, window, _| {
            let recorder = recorder.clone();
            let weak_cancel = weak_cancel.clone();
            let weak_clear = weak_clear.clone();
            let weak_close = weak_close.clone();
            let title = title.clone();
            let footer = h_flex()
                .gap_2()
                .justify_end()
                .when(has_binding, |this| {
                    this.child(
                        Button::new("shortcut-capture-clear")
                            .label("清除绑定")
                            .ghost()
                            .on_click(move |_, window, cx| {
                                let _ = weak_clear
                                    .update(cx, |panel, cx| panel.clear_from_dialog(window, cx));
                            }),
                    )
                })
                .child(
                    Button::new("shortcut-capture-cancel")
                        .label("取消")
                        .outline()
                        .on_click(move |_, window, cx| {
                            let _ = weak_cancel
                                .update(cx, |panel, cx| panel.cancel_capture(window, cx));
                        }),
                );

            dialog
                .title(title)
                .w(rems(30.).to_pixels(window.rem_size()))
                .entrance(DialogEntrance::None)
                .content(move |content, _, _| content.child(recorder.clone()))
                .footer(DialogFooter::new().child(footer))
                .on_close(move |_, _, cx| {
                    let _ = weak_close.update(cx, |panel, cx| panel.dialog_closed(cx));
                })
        });
    }

    fn capture_key(
        &mut self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((id, recorder)) = self
            .capture
            .as_ref()
            .map(|capture| (capture.id, capture.recorder.clone()))
        else {
            return false;
        };

        // 单独按修饰键时继续等真正的按键；同时吞掉事件，避免触发现有键位。
        if keystroke.is_modifier_key() {
            return true;
        }

        let plain = !keystroke.modifiers.modified();
        if plain && keystroke.key.eq_ignore_ascii_case("escape") {
            self.cancel_capture(window, cx);
            return true;
        }
        if plain && matches!(keystroke.key.as_str(), "backspace" | "delete") {
            self.apply_capture_binding(id, None, &recorder, window, cx);
            return true;
        }

        let os = cx.platform_info().os;
        match Shortcut::from_keystroke(keystroke, os) {
            Ok(shortcut) => {
                if let Some(other) = shortcuts::conflict(cx, id, &shortcut) {
                    let message = format!("与「{}」冲突，请按其他组合键", other.label());
                    recorder.update(cx, |recorder, cx| recorder.set_error(Some(message), cx));
                    cx.notify();
                } else {
                    self.apply_capture_binding(id, Some(shortcut), &recorder, window, cx);
                }
            }
            Err(message) => {
                recorder.update(cx, |recorder, cx| recorder.set_error(Some(message), cx));
                cx.notify();
            }
        }
        true
    }

    fn apply_capture_binding(
        &mut self,
        id: ShortcutId,
        value: Option<Shortcut>,
        recorder: &Entity<ShortcutRecorder>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match shortcuts::set_binding(id, value, cx) {
            Ok(()) => {
                self.capture = None;
                window.close_dialog(cx);
                cx.notify();
            }
            Err(error) => {
                let message = format!("保存快捷键失败：{error}");
                recorder.update(cx, |recorder, cx| recorder.set_error(Some(message), cx));
                cx.notify();
            }
        }
    }

    fn clear_from_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, recorder)) = self
            .capture
            .as_ref()
            .map(|capture| (capture.id, capture.recorder.clone()))
        else {
            return;
        };
        self.apply_capture_binding(id, None, &recorder, window, cx);
    }

    fn cancel_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.capture = None;
        window.close_dialog(cx);
        cx.notify();
    }

    fn dialog_closed(&mut self, cx: &mut Context<Self>) {
        if self.capture.take().is_some() {
            cx.notify();
        }
    }

    fn reset_one(&mut self, id: ShortcutId, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(error) = shortcuts::reset_binding(id, cx) {
            window.push_notification(Notification::error(error), cx);
        }
        cx.notify();
    }

    fn reset_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(error) = shortcuts::reset_all(cx) {
            window.push_notification(Notification::error(error), cx);
        }
        cx.notify();
    }

    fn render_row(
        &self,
        id: ShortcutId,
        settings: &ShortcutSettings,
        os: OperatingSystem,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let binding = settings.binding(id, os);
        let display = binding
            .as_ref()
            .map(|shortcut| shortcut.label(os))
            .unwrap_or_else(|| "未设置".to_string());
        let shortcut_button = Button::new(SharedString::from(format!("shortcut-{}", id.key())))
            .outline()
            .small()
            .w(rems(9.))
            .justify_center()
            .track_focus(
                self.focus_handles
                    .get(&id)
                    .expect("每条快捷键都有稳定的焦点句柄"),
            )
            .accessibility_label(format!("{}：{}，点击修改", id.label(), display))
            .tooltip("点击后按下新的快捷键")
            .child(match &binding {
                Some(shortcut) => Kbd::new(shortcut.keystroke(os)).into_any_element(),
                None => div()
                    .text_xs()
                    .text_color(muted)
                    .child("未设置")
                    .into_any_element(),
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.begin_capture(id, window, cx);
            }));

        h_flex()
            .id(SharedString::from(format!("shortcut-row-{}", id.key())))
            .test_support()
            .w_full()
            .gap_3()
            .items_center()
            .py_1()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(div().text_sm().child(id.label()))
                    .child(div().text_xs().text_color(muted).child(id.hint())),
            )
            .child(shortcut_button)
            // 固定尾槽，有没有「恢复默认」按钮都不会让快捷键列错位。
            .child(
                div()
                    .w_7()
                    .flex()
                    .justify_center()
                    .when(settings.is_overridden(id), |this| {
                        this.child(
                            Button::new(SharedString::from(format!("reset-shortcut-{}", id.key())))
                                .ghost()
                                .xsmall()
                                .icon(IconName::Undo2)
                                .accessibility_label(format!("恢复「{}」的默认快捷键", id.label()))
                                .tooltip("恢复默认")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.reset_one(id, window, cx);
                                })),
                        )
                    }),
            )
            .into_any_element()
    }
}

impl Render for ShortcutSettingsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let os = cx.platform_info().os;
        let settings = shortcuts::current(cx);
        let has_overrides = settings.has_overrides();

        let header = h_flex()
            .w_full()
            .gap_3()
            .items_start()
            .justify_between()
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("快捷键"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child("点击右侧快捷键后按下新的组合键；修改立即生效并保存到本地。"),
                    ),
            )
            .when(has_overrides, |this| {
                this.child(
                    Button::new("reset-all-shortcuts")
                        .label("全部恢复默认")
                        .outline()
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.reset_all(window, cx);
                        })),
                )
            });

        let mut sections = v_flex().w_full().gap_3();
        for scope in ShortcutScope::ALL {
            let rows = ShortcutId::ALL
                .into_iter()
                .filter(|id| id.scope() == scope)
                .map(|id| self.render_row(id, &settings, os, cx));
            sections = sections.child(
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(muted)
                            .child(scope.label()),
                    )
                    .children(rows),
            );
        }

        v_flex().w_full().gap_3().child(header).child(sections)
    }
}

struct ShortcutRecorder {
    id: ShortcutId,
    error: Option<String>,
}

impl ShortcutRecorder {
    fn new(id: ShortcutId, cx: &mut Context<Self>) -> Self {
        cx.observe_global::<ShortcutSettings>(|_, cx| cx.notify())
            .detach();
        cx.observe_global::<gpui_kit::base::Theme>(|_, cx| cx.notify())
            .detach();
        Self { id, error: None }
    }

    fn set_error(&mut self, error: Option<String>, cx: &mut Context<Self>) {
        if self.error != error {
            self.error = error;
            cx.notify();
        }
    }
}

impl Render for ShortcutRecorder {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let danger = theme.danger;
        let border = theme.border;
        let os = cx.platform_info().os;
        let current = shortcuts::binding(cx, self.id);

        v_flex()
            .id("shortcut-recorder")
            .test_support()
            .w_full()
            .gap_3()
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("为「{}」设置快捷键", self.id.label())),
                    )
                    .child(div().text_xs().text_color(muted).child(self.id.hint())),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().text_xs().text_color(muted).child("当前"))
                    .child(match current {
                        Some(shortcut) => Kbd::new(shortcut.keystroke(os)).into_any_element(),
                        None => div()
                            .text_xs()
                            .text_color(muted)
                            .child("未设置")
                            .into_any_element(),
                    }),
            )
            .child(
                div()
                    .w_full()
                    .p_4()
                    .rounded_lg()
                    .border_1()
                    .border_color(if self.error.is_some() { danger } else { border })
                    .bg(theme.muted)
                    .child(
                        v_flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(IconName::Search).size_5().text_color(muted))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("请按下新的快捷键…"),
                            )
                            .child(div().text_xs().text_color(muted).child(format!(
                                "需包含 {} 修饰键；F1–F12 可单独使用。",
                                shortcuts::modifier_hint(os)
                            )))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child("按 Backspace 清除绑定，按 Esc 取消。"),
                            ),
                    ),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .id("shortcut-recorder-error")
                        .test_support()
                        .text_xs()
                        .text_color(danger)
                        .child(error),
                )
            })
    }
}
