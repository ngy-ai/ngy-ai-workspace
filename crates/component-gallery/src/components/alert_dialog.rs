//! AlertDialog 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/alert-dialog/
//! 要点：通过 `window.open_alert_dialog(cx, ...)` 打开确认对话框；
//! `.title(...)`/`.description(...)` 设置文案，`.confirm()` 显示确定与取消按钮（默认仅确定按钮），
//! `.icon(...)` 显示图标，`.entrance(...)` 设置入场动画，`.on_ok(...)` 处理确认回调。
//! AlertDialog 按设计不允许点击遮罩关闭；顶部开启 overlay_closable 时改用 Dialog 演示该选项。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariant, ButtonVariants as _},
    checkbox::Checkbox,
    dialog::{DialogAction, DialogButtonProps, DialogClose, DialogEntrance, DialogFooter},
    h_flex,
    select::Select,
    v_flex,
};
use gpui_kit::*;

fn option_checkbox(
    id: &'static str,
    label: &'static str,
    checked: bool,
    set: impl Fn(&mut ComponentExample, bool) + 'static,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    Checkbox::new(id)
        .label(label)
        .checked(checked)
        .on_change(cx.listener(move |this, checked, _, cx| {
            set(this, *checked);
            this.last_action = Some(format!(
                "{label}：{}",
                if *checked { "开启" } else { "关闭" }
            ));
            cx.notify();
        }))
}

fn entrance_from_str(value: &str) -> DialogEntrance {
    match value {
        "Fade" => DialogEntrance::Fade,
        "FadeSlide" => DialogEntrance::FadeSlide,
        "None" => DialogEntrance::None,
        _ => DialogEntrance::SlideDown,
    }
}

fn width_from_str(value: &str) -> Pixels {
    match value {
        "560" => px(560.),
        "640" => px(640.),
        _ => px(448.),
    }
}

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let options = div()
        .w_full()
        .p_4()
        .rounded_xl()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().group_box)
        .child(
            h_flex()
                .w_full()
                .flex_wrap()
                .items_center()
                .gap_4()
                .child(option_checkbox(
                    "alert-dialog-overlay-closable",
                    "overlay_closable",
                    example.alert_dialog_overlay_closable,
                    |this, checked| this.alert_dialog_overlay_closable = checked,
                    cx,
                ))
                .child(option_checkbox(
                    "alert-dialog-close-button",
                    "close_button",
                    example.alert_dialog_close_button,
                    |this, checked| this.alert_dialog_close_button = checked,
                    cx,
                ))
                .child(option_checkbox(
                    "alert-dialog-keyboard",
                    "keyboard (Esc)",
                    example.alert_dialog_keyboard,
                    |this, checked| this.alert_dialog_keyboard = checked,
                    cx,
                ))
                .child(option_checkbox(
                    "alert-dialog-show-icon",
                    "show_icon",
                    example.alert_dialog_show_icon,
                    |this, checked| this.alert_dialog_show_icon = checked,
                    cx,
                ))
                .child(option_checkbox(
                    "alert-dialog-centered",
                    "centered",
                    example.alert_dialog_centered,
                    |this, checked| this.alert_dialog_centered = checked,
                    cx,
                ))
                .child(option_checkbox(
                    "alert-dialog-show-cancel",
                    "show_cancel",
                    example.alert_dialog_show_cancel,
                    |this, checked| this.alert_dialog_show_cancel = checked,
                    cx,
                ))
                .child(option_checkbox(
                    "alert-dialog-danger",
                    "danger",
                    example.alert_dialog_danger,
                    |this, checked| this.alert_dialog_danger = checked,
                    cx,
                ))
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_sm().child("入场动画"))
                        .child(
                            Select::new(&example.alert_dialog_entrance)
                                .id("alert-dialog-entrance-select")
                                .accessibility_label("入场动画")
                                .w(px(112.)),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_sm().child("宽度"))
                        .child(
                            Select::new(&example.alert_dialog_width)
                                .id("alert-dialog-width-select")
                                .accessibility_label("宽度")
                                .w(px(88.)),
                        ),
                )
                .child(
                    div()
                        .ml_auto()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "事件：{}",
                            example.last_action.as_deref().unwrap_or("无")
                        )),
                ),
        );

    let content = h_flex().gap_3().child(
        Button::new("alert-dialog-open")
            .danger()
            .label("删除项目")
            .on_click(cx.listener(|this, _, window, cx| {
                let entity = cx.entity();
                let overlay_closable = this.alert_dialog_overlay_closable;
                let close_button = this.alert_dialog_close_button;
                let keyboard = this.alert_dialog_keyboard;
                let show_icon = this.alert_dialog_show_icon;
                let centered = this.alert_dialog_centered;
                let show_cancel = this.alert_dialog_show_cancel;
                let danger = this.alert_dialog_danger;
                let entrance = entrance_from_str(
                    this.alert_dialog_entrance
                        .read(cx)
                        .selected_value()
                        .copied()
                        .unwrap_or("SlideDown"),
                );
                let width = width_from_str(
                    this.alert_dialog_width
                        .read(cx)
                        .selected_value()
                        .copied()
                        .unwrap_or("448"),
                );

                let ok_entity = entity.clone();
                let cancel_entity = entity.clone();
                let props = DialogButtonProps::default()
                    .ok_text("删除")
                    .cancel_text("取消")
                    .ok_variant(if danger {
                        ButtonVariant::Danger
                    } else {
                        ButtonVariant::Primary
                    })
                    .show_cancel(show_cancel)
                    .on_ok(move |_, _, cx| {
                        ok_entity.update(cx, |this, cx| {
                            this.last_action = Some("确认删除".to_string());
                            cx.notify();
                        });
                        true
                    })
                    .on_cancel(move |_, _, cx| {
                        cancel_entity.update(cx, |this, cx| {
                            this.last_action = Some("取消删除".to_string());
                            cx.notify();
                        });
                        true
                    });

                if overlay_closable {
                    window.open_dialog(cx, move |dialog, _, app| {
                        let mut footer = DialogFooter::new().justify_center();
                        if show_cancel {
                            footer =
                                footer.child(DialogClose::new().child(
                                    Button::new("alert-dialog-cancel").outline().label("取消"),
                                ));
                        }
                        let ok_button = if danger {
                            Button::new("alert-dialog-ok").danger().label("删除")
                        } else {
                            Button::new("alert-dialog-ok").primary().label("删除")
                        };
                        let description: AnyElement = if show_icon {
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(Icon::new(IconName::Trash).text_color(app.theme().danger))
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(app.theme().muted_foreground)
                                        .child("删除后无法恢复，请确认是否继续。"),
                                )
                                .into_any_element()
                        } else {
                            div()
                                .text_sm()
                                .text_color(app.theme().muted_foreground)
                                .child("删除后无法恢复，请确认是否继续。")
                                .into_any_element()
                        };
                        let mut dialog = dialog
                            .title("删除这个项目？")
                            .width(width)
                            .close_button(close_button)
                            .keyboard(keyboard)
                            .entrance(entrance)
                            .overlay_closable(true)
                            .button_props(props.clone())
                            .child(description)
                            .footer(footer.child(DialogAction::new().child(ok_button)));
                        if centered {
                            dialog = dialog.centered();
                        }
                        dialog
                    });
                } else {
                    window.open_alert_dialog(cx, move |alert, _, app| {
                        let mut alert = alert
                            .title("删除这个项目？")
                            .description("删除后无法恢复，请确认是否继续。")
                            .confirm()
                            .width(width)
                            .close_button(close_button)
                            .keyboard(keyboard)
                            .entrance(entrance)
                            .button_props(props.clone());
                        if show_icon {
                            alert = alert
                                .icon(Icon::new(IconName::Trash).text_color(app.theme().danger));
                        }
                        if centered {
                            alert = alert.centered();
                        }
                        alert
                    });
                }

                this.last_action = Some(if overlay_closable {
                    "打开 AlertDialog（overlay_closable 由 Dialog 演示）".to_string()
                } else {
                    "打开 AlertDialog".to_string()
                });
                cx.notify();
            })),
    );

    let tip = format!(
        "最近操作：{}。AlertDialog 按设计不支持点击遮罩关闭；开启 overlay_closable 时改用 Dialog 演示该选项。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("AlertDialog 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("警告对话框打断当前操作并要求用户明确回应，适合删除数据等不可撤销的重要确认。顶部选项实时切换关闭方式、动画与按钮。"),
                ),
        )
        .child(options)
        .child(
            div()
                .w_full()
                .p_6()
                .rounded_xl()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(content),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(tip),
        )
}

crate::component_test!("alert-dialog");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls_change_alert_dialog(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_alert_dialog_config(cx).await;
    }
}
