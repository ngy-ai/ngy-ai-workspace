//! Message 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/message/
//! 要点：`Message::new()` 组合头像、头部、内容与页脚命名槽位，
//! `.alignment(MessageAlignment::End)` 把消息靠右；`MessageGroup` 聚合连续消息。
//! 顶部配置项实时切换头像、页脚与首条消息的对齐方式。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    bubble::Bubble,
    message::{
        Message, MessageAlignment, MessageContent, MessageFooter, MessageGroup, MessageHeader,
    },
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("message-avatar", "avatar", true),
    ("message-footer", "footer", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("message-alignment", "alignment", &["Start", "End"], 0)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_avatar = example.options.flag("message-avatar", true);
    let show_footer = example.options.flag("message-footer", true);
    let alignment = match example.options.choice("message-alignment", 0) {
        0 => MessageAlignment::Start,
        _ => MessageAlignment::End,
    };

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let mut first = Message::new().alignment(alignment);
    if show_avatar {
        first = first.avatar(
            div()
                .w(px(30.))
                .h(px(30.))
                .rounded_full()
                .bg(cx.theme().primary)
                .flex()
                .items_center()
                .justify_center()
                .text_color(cx.theme().primary_foreground)
                .child("AI"),
        );
    }
    first = first
        .header(MessageHeader::new().child("助手").child("10:00"))
        .content(MessageContent::new().bubble(Bubble::new().child("你好！有什么可以帮你？")));

    let mut second = Message::new()
        .alignment(MessageAlignment::End)
        .header(MessageHeader::new().child("我"))
        .content(MessageContent::new().bubble(Bubble::new().child("帮我看看这段代码。")));
    if show_footer {
        second = second.footer(MessageFooter::new().child("已送达"));
    }

    let content = v_flex().w_full().gap_4().child(first).child(second).child(
        MessageGroup::new().child("提示：MessageGroup 用于把同一发送者的连续消息放在一起。"),
    );

    let tip = "Message::new().avatar(...).header(MessageHeader::new()...).content(MessageContent::new().bubble(...)) 组装消息；.alignment(MessageAlignment::End) 靠右；MessageGroup 聚合连续消息。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Message 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Message 把消息拆成头像/头部/内容/页脚槽位，alignment 决定靠左或靠右。顶部选项实时切换头像、页脚与对齐方式。"),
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

crate::component_test!("message");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "message",
            &[("message-avatar", true), ("message-footer", true)],
            &[("message-alignment", &["Start", "End"], 0)],
            cx,
        )
        .await;
    }
}
