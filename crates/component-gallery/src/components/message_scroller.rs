//! Message Scroller 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/message-scroller/
//! 要点：`MessageScrollerState::new(n, cx)` 管理虚拟列表滚动与尾部跟随，
//! `MessageScroller::new(id, state, render)` 逐行渲染消息，自带滚动条与「跳到最新」按钮。
//! 顶部配置项实时切换滚动条、跳到最新按钮与按钮文案。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    message_scroller::{MessageScroller, MessageScrollerState},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("message-scroller-scrollbar", "scrollbar", true),
    ("message-scroller-jump-button", "jump_button", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "message-scroller-label",
    "jump_label",
    &["跳到最新", "回到最新", "Latest"],
    0,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let scrollbar = example.options.flag("message-scroller-scrollbar", true);
    let jump_button = example.options.flag("message-scroller-jump-button", true);
    let label_index = example.options.choice("message-scroller-label", 0);
    let jump_label = ["跳到最新", "回到最新", "Latest"][label_index];

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let messages = [
        "欢迎使用消息滚动容器",
        "这是一条较早的消息",
        "向下滚动可查看后面的内容",
        "新消息会自动跟随到最新",
        "向上滚动会出现「跳到最新」按钮",
    ];
    let state = cx.new(|cx| MessageScrollerState::new(messages.len(), cx));
    let content = div().h(px(220.)).child(
        MessageScroller::new("example-message-scroller", state, move |ix, _, cx| {
            div()
                .p_3()
                .rounded_lg()
                .bg(cx.theme().muted.opacity(0.4))
                .child(messages[ix])
        })
        .scrollbar(scrollbar)
        .jump_button(jump_button)
        .with_jump_button_label(jump_label),
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Message Scroller 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Message Scroller 专用于聊天记录：虚拟滚动、自动跟随尾部，并提供跳到最新按钮。"),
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
                .child("MessageScrollerState::new(n, cx) 持有滚动状态；MessageScroller::new(id, state, |ix, window, cx| ...) 渲染每一行；.with_jump_button_label(...) 定制按钮文案。"),
        )
}

crate::component_test!("message-scroller");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "message-scroller",
            &[
                ("message-scroller-scrollbar", true),
                ("message-scroller-jump-button", true),
            ],
            &[(
                "message-scroller-label",
                &["跳到最新", "回到最新", "Latest"],
                0,
            )],
            cx,
        )
        .await;
    }
}
