//! Spinner 加载指示器
//!
//! 参考：https://gpui-kit.com/zh-CN/component/spinner/
//! 要点：`Spinner::new()` 创建旋转指示器，`Sizable` 控制尺寸，
//! `.color(...)` 设置颜色，`.icon(...)` 自定义旋转图标，`.ease(...)` 调整缓动函数。
//! 顶部配置项切换中间指示器的尺寸与自定义图标颜色。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, spinner::Spinner, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("spinner-custom", "custom", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "spinner-size",
    "size",
    &["XSmall", "Small", "Medium", "Large"],
    2,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let custom = example.options.flag("spinner-custom", false);
    let size_index = example.options.choice("spinner-size", 2);
    let mut controlled = match size_index {
        0 => Spinner::new().xsmall(),
        1 => Spinner::new().small(),
        3 => Spinner::new().large(),
        _ => Spinner::new(),
    };
    if custom {
        controlled = controlled
            .icon(IconName::RefreshCw)
            .color(cx.theme().primary);
    }

    let label = |text: &'static str| {
        div()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(text)
    };
    let content = h_flex()
        .items_center()
        .gap_8()
        .child(
            v_flex()
                .items_center()
                .gap_2()
                .child(Spinner::new().xsmall())
                .child(label("超小")),
        )
        .child(
            v_flex()
                .items_center()
                .gap_2()
                .child(Spinner::new().small())
                .child(label("小")),
        )
        .child(
            v_flex()
                .items_center()
                .gap_2()
                .child(controlled)
                .child(label("中")),
        )
        .child(
            v_flex()
                .items_center()
                .gap_2()
                .child(Spinner::new().large())
                .child(label("大")),
        )
        .child(
            v_flex()
                .items_center()
                .gap_2()
                .child(
                    Spinner::new()
                        .icon(IconName::RefreshCw)
                        .color(cx.theme().primary),
                )
                .child(label("自定义图标与颜色")),
        );
    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "Spinner::new() 创建指示器，.xsmall()/.small()/.large() 设尺寸，.color(...) 设颜色，.icon(...) 自定义图标。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Spinner 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("加载指示器用于表示一个正在进行、耗时未知的操作，支持多档尺寸与自定义图标颜色。"),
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

crate::component_test!("spinner");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "spinner",
            &[("spinner-custom", false)],
            &[("spinner-size", &["XSmall", "Small", "Medium", "Large"], 2)],
            cx,
        )
        .await;
    }
}
