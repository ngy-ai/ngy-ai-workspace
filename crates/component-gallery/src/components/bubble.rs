//! Bubble 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/bubble/
//! 要点：`.with_variant(...)` 切换外观（Filled/Secondary/Muted/Outline/Ghost/Destructive），
//! `.alignment(...)` 控制左右，`BubbleReactions` 附加表情反馈。
//! 顶部配置项控制第一个气泡的外观与反馈区是否显示。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    bubble::{Bubble, BubbleReactions, BubbleVariant},
    message::MessageAlignment,
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("bubble-reactions", "reactions", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "bubble-variant",
    "variant",
    &[
        "Filled",
        "Secondary",
        "Muted",
        "Outline",
        "Ghost",
        "Destructive",
    ],
    0,
)];

fn variant_bubble(index: usize) -> Bubble {
    let bubble = Bubble::new();
    match index {
        1 => bubble.with_variant(BubbleVariant::Secondary),
        2 => bubble.with_variant(BubbleVariant::Muted),
        3 => bubble.with_variant(BubbleVariant::Outline),
        4 => bubble.with_variant(BubbleVariant::Ghost),
        5 => bubble.with_variant(BubbleVariant::Destructive),
        _ => bubble.with_variant(BubbleVariant::Filled),
    }
}

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let variant = example.options.choice("bubble-variant", 0);
    let reactions = example.options.flag("bubble-reactions", true);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let mut content = v_flex()
        .w_full()
        .gap_4()
        .child(variant_bubble(variant).child("主要气泡：填充样式"))
        .child(
            Bubble::new()
                .with_variant(BubbleVariant::Secondary)
                .alignment(MessageAlignment::End)
                .child("次要气泡：靠右显示"),
        )
        .child(
            Bubble::new()
                .with_variant(BubbleVariant::Outline)
                .child("描边气泡"),
        )
        .child(
            Bubble::new()
                .with_variant(BubbleVariant::Ghost)
                .child("无背景气泡"),
        );

    if reactions {
        content = content.child(
            Bubble::new()
                .child("带反馈的气泡")
                .reactions(BubbleReactions::new().child("👍 2")),
        );
    }

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Bubble 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Bubble 是聊天气泡容器，负责外观、对齐与反馈区，内容可直接作为子元素加入。顶部选项实时切换第一个气泡的外观。"),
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
                .child("Bubble::new().with_variant(BubbleVariant::Filled) 创建气泡；.alignment(MessageAlignment::End) 靠右；.reactions(BubbleReactions::new().child(...)) 附加表情反馈。"),
        )
}

crate::component_test!("bubble");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "bubble",
            &[("bubble-reactions", true)],
            &[(
                "bubble-variant",
                &[
                    "Filled",
                    "Secondary",
                    "Muted",
                    "Outline",
                    "Ghost",
                    "Destructive",
                ],
                0,
            )],
            cx,
        )
        .await;
    }
}
