//! HoverCard 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/hover-card/
//! 要点：`HoverCard::new(id)` 创建悬停卡片，`.trigger(...)` 指定触发元素，`.content(...)` 提供内容；
//! `.open_delay(...)/.close_delay(...)` 控制显示与隐藏延迟，默认 600ms / 300ms。
//! 顶部配置项实时切换触发器图标、外观与显示/隐藏延迟。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    hover_card::HoverCard,
    v_flex,
};
use gpui_kit::*;
use std::time::Duration;

static FLAGS: &[(&str, &str, bool)] = &[
    ("hover-card-icon", "show_icon", true),
    ("hover-card-appearance", "appearance", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[
    (
        "hover-card-open-delay",
        "open_delay",
        &["0ms", "200ms", "600ms", "1000ms"],
        1,
    ),
    (
        "hover-card-close-delay",
        "close_delay",
        &["0ms", "150ms", "300ms"],
        1,
    ),
];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_icon = example.options.flag("hover-card-icon", true);
    let appearance = example.options.flag("hover-card-appearance", true);
    let open_delay_ms = [0u64, 200, 600, 1000][example.options.choice("hover-card-open-delay", 1)];
    let close_delay_ms = [0u64, 150, 300][example.options.choice("hover-card-close-delay", 1)];

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let mut trigger = Button::new("hover-card-trigger").ghost().label("悬停查看");
    if show_icon {
        trigger = trigger.icon(IconName::UserRound);
    }

    let content = HoverCard::new("hover-card-demo")
        .open_delay(Duration::from_millis(open_delay_ms))
        .close_delay(Duration::from_millis(close_delay_ms))
        .appearance(appearance)
        .trigger(trigger)
        .content(|_, _, content_cx| {
            v_flex()
                .gap_1()
                .child(div().font_semibold().child("用户卡片"))
                .child(
                    div()
                        .text_sm()
                        .child("鼠标悬停在触发器上即可看到这张卡片。"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(content_cx.theme().muted_foreground)
                        .child("可通过 .open_delay(...) 调整出现延迟。"),
                )
        });

    let tip = "HoverCard::new(id) 后用 .trigger(...) 与 .content(...) 组合；.open_delay(...)/.close_delay(...) 控制延迟。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("HoverCard 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("悬停卡片在鼠标停留在触发元素上时展示预览信息，适合用户资料、术语解释等轻量内容。顶部选项实时切换延迟与外观。"),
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

crate::component_test!("hover-card");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "hover-card",
            &[("hover-card-icon", true), ("hover-card-appearance", true)],
            &[
                (
                    "hover-card-open-delay",
                    &["0ms", "200ms", "600ms", "1000ms"],
                    1,
                ),
                ("hover-card-close-delay", &["0ms", "150ms", "300ms"], 1),
            ],
            cx,
        )
        .await;
    }
}
