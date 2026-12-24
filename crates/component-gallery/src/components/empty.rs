//! 空状态（Empty）示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/empty/
//! 要点：`Empty` 提供 header/content 两个插槽，`EmptyHeader` 内可放媒体、标题与描述，
//! `.with_variant(EmptyMediaVariant::Icon)` 给图标加统一的框样式。
//! 顶部配置项实时切换媒体样式与操作按钮。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, StyledExt as _,
    button::{Button, ButtonVariants as _},
    empty::{
        Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant,
        EmptyTitle,
    },
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("empty-show-action", "show_action", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("empty-variant", "variant", &["Default", "Icon"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_action = example.options.flag("empty-show-action", true);
    let variant_ix = example.options.choice("empty-variant", 1);
    let variant = if variant_ix == 1 {
        EmptyMediaVariant::Icon
    } else {
        EmptyMediaVariant::Default
    };
    let options = example.options_panel(cx, FLAGS, CHOICES);

    let empty = Empty::new().header(
        EmptyHeader::new()
            .media(
                EmptyMedia::new()
                    .with_variant(variant)
                    .child(Icon::new(IconName::Inbox)),
            )
            .title(EmptyTitle::new().child("暂无消息"))
            .description(EmptyDescription::new().child("当收到新消息时，它们会显示在这里。")),
    );
    let content = if show_action {
        empty.content(
            EmptyContent::new().child(
                Button::new("empty-action")
                    .primary()
                    .label("新建消息")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.last_action = Some("点击了新建消息".to_string());
                        cx.notify();
                    })),
            ),
        )
    } else {
        empty
    };

    let tip = format!(
        "最近操作：{}。Empty 的媒体、标题、描述分别由 EmptyMedia/EmptyTitle/EmptyDescription 提供，content 放操作按钮。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Empty 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("空状态在没有数据或结果时给出说明和下一步操作，避免界面看起来像出了故障。"),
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

crate::component_test!("empty");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "empty",
            &[("empty-show-action", true)],
            &[("empty-variant", &["Default", "Icon"], 1)],
            cx,
        )
        .await;
    }
}
