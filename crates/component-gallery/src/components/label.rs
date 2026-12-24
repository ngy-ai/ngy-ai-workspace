//! 文本标签（Label）示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/label/
//! 要点：`Label::new(...)` 创建可访问性友好的文本标签，`.secondary(...)` 添加次要文本，
//! `.masked(true)` 遮蔽内容，`.highlights(...)` 高亮匹配片段。
//! 顶部配置项实时切换次要文本、遮蔽与高亮。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, label::Label, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("label-secondary", "secondary", true),
    ("label-masked", "masked", true),
    ("label-highlights", "highlights", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_secondary = example.options.flag("label-secondary", true);
    let masked = example.options.flag("label-masked", true);
    let highlights = example.options.flag("label-highlights", true);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let mut secondary = Label::new("带副文本");
    if show_secondary {
        secondary = secondary.secondary("（次要信息）");
    }
    let mut secret = Label::new("api-token-123456");
    if masked {
        secret = secret.masked(true);
    }
    secret = secret.id("label-secret");
    let mut highlighted = Label::new("GPUI Kit 组件库");
    if highlights {
        highlighted = highlighted.highlights("GPUI");
    }

    let content = v_flex()
        .gap_3()
        .child(Label::new("普通标签"))
        .child(secondary)
        .child(secret)
        .child(highlighted)
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xs().child("循环中生成的标签需要显式 id："))
                .child(Label::new("项目一").id("label-item-1"))
                .child(Label::new("项目二").id("label-item-2"))
                .child(Label::new("项目三").id("label-item-3")),
        );

    let tip = format!(
        "最近操作：{}。Label 默认以代码位置为 id；同一位置在循环中生成多个标签时必须用 .id(...) 指定唯一值。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Label 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("文本标签用于展示带可访问性语义的文字，支持次要文本、遮蔽与高亮。顶部选项实时切换这些特性。"),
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

crate::component_test!("label");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "label",
            &[
                ("label-secondary", true),
                ("label-masked", true),
                ("label-highlights", true),
            ],
            &[],
            cx,
        )
        .await;
    }
}
