//! Dialog 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/dialog/
//! 要点：通过 `window.open_dialog(cx, ...)` 打开模态对话框，builder 在浮层重建时可能再次执行；
//! `.title(...)`/`.content(...)`/`.footer(...)` 组织内容，`.button_props(...)` 配置按钮文案与回调。
//! 顶部配置项实时切换按钮文案、取消按钮与对话框宽度。

use crate::example::ComponentExample;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{Dialog, DialogButtonProps, DialogContent},
    h_flex, v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("dialog-show-cancel", "show_cancel", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[
    ("dialog-ok-text", "ok_text", &["保存", "确定", "提交"], 0),
    ("dialog-width", "width", &["360", "420", "520"], 1),
];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_cancel = example.options.flag("dialog-show-cancel", true);
    let ok_ix = example.options.choice("dialog-ok-text", 0);
    let ok_text = ["保存", "确定", "提交"][ok_ix];
    let width_ix = example.options.choice("dialog-width", 1);
    let width = match width_ix {
        0 => 360.,
        2 => 520.,
        _ => 420.,
    };
    let options = example.options_panel(cx, FLAGS, CHOICES);

    let content = h_flex().gap_3().child(
        Button::new("dialog-open")
            .primary()
            .label("打开对话框")
            .on_click(move |_, window, cx| {
                window.open_dialog(cx, move |dialog: Dialog, _, _| {
                    dialog
                        .title("编辑个人资料")
                        .width(px(width))
                        .content(|content: DialogContent, _, content_cx| {
                            content.child(
                                v_flex().gap_2().child("在这里修改你的昵称与简介。").child(
                                    div()
                                        .text_sm()
                                        .text_color(content_cx.theme().muted_foreground)
                                        .child("点击“保存”确认，或按 Esc 取消。"),
                                ),
                            )
                        })
                        .button_props(
                            DialogButtonProps::default()
                                .ok_text(ok_text)
                                .show_cancel(show_cancel),
                        )
                });
            }),
    );

    let tip = format!(
        "最近操作：{}。Dialog 通过 window.open_dialog 打开，.button_props(...) 自定义确定/取消按钮。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Dialog 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("对话框用于让用户专注于一项任务或确认操作，打开时会聚焦其中并阻止与背景交互。"),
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

crate::component_test!("dialog");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "dialog",
            &[("dialog-show-cancel", true)],
            &[
                ("dialog-ok-text", &["保存", "确定", "提交"], 0),
                ("dialog-width", &["360", "420", "520"], 1),
            ],
            cx,
        )
        .await;
    }
}
