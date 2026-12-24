//! Tag 标签
//!
//! 参考：https://gpui-kit.com/zh-CN/component/tag/
//! 要点：`Tag::primary()/success()/warning()/danger()/info()/secondary()` 使用预设样式，
//! `.outline()` 切换描边，`Sizable` 控制尺寸，`Tag::color(ColorName::Blue)` 使用主题色。
//! 顶部配置项实时切换预览标签的变体、描边与尺寸。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, ColorName, Sizable as _, h_flex, tag::Tag, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("tag-outline", "outline", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[
    (
        "tag-variant",
        "variant",
        &[
            "Primary",
            "Secondary",
            "Success",
            "Warning",
            "Danger",
            "Info",
        ],
        0,
    ),
    ("tag-size", "size", &["Small", "Medium"], 1),
];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let outline = example.options.flag("tag-outline", false);
    let variant = example.options.choice("tag-variant", 0);
    let size = example.options.choice("tag-size", 1);

    let mut preview = match variant {
        1 => Tag::secondary(),
        2 => Tag::success(),
        3 => Tag::warning(),
        4 => Tag::danger(),
        5 => Tag::info(),
        _ => Tag::primary(),
    };
    if outline {
        preview = preview.outline();
    }
    if size == 0 {
        preview = preview.small();
    }
    let preview = preview.child("配置预览");

    let content = v_flex()
        .gap_6()
        .child(
            v_flex()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("当前配置预览"),
                )
                .child(h_flex().flex_wrap().gap_3().child(preview)),
        )
        .child(
            v_flex()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("预设样式"),
                )
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_3()
                        .child(Tag::primary().child("主要"))
                        .child(Tag::secondary().child("次要"))
                        .child(Tag::success().child("成功"))
                        .child(Tag::warning().child("警告"))
                        .child(Tag::danger().child("危险"))
                        .child(Tag::info().child("信息")),
                ),
        )
        .child(
            v_flex()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("描边、主题色、尺寸与圆角"),
                )
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_3()
                        .child(Tag::primary().outline().child("描边主要"))
                        .child(Tag::success().outline().child("描边成功"))
                        .child(Tag::color(ColorName::Blue).child("蓝色"))
                        .child(Tag::color(ColorName::Purple).child("紫色"))
                        .child(Tag::secondary().small().child("小号"))
                        .child(Tag::secondary().rounded_full().child("全圆角")),
                ),
        );

    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "Tag::primary()/success()/... 使用预设样式，.outline() 描边，.small() 设尺寸，Tag::color(ColorName::Blue) 用主题色。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Tag 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("标签用于标识状态、分类或属性，提供多种语义颜色和描边样式。顶部选项实时切换预览标签。"),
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

crate::component_test!("tag");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "tag",
            &[("tag-outline", false)],
            &[
                (
                    "tag-variant",
                    &[
                        "Primary",
                        "Secondary",
                        "Success",
                        "Warning",
                        "Danger",
                        "Info",
                    ],
                    0,
                ),
                ("tag-size", &["Small", "Medium"], 1),
            ],
            cx,
        )
        .await;
    }
}
