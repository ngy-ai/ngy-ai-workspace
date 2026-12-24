//! Tooltip 文字提示
//!
//! 参考：https://gpui-kit.com/zh-CN/component/tooltip/
//! 要点：`Tooltip::new("文本").build(window, cx)` 构建提示视图；组件（如 Button）通常直接
//! 提供 `.tooltip("...")` 方法，普通元素可用 GPUI 的 `.tooltip(...)` 扩展挂载提示。
//! 顶部配置项切换显示延迟与自定义触发元素。

use std::time::Duration;

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, button::Button, h_flex, tooltip::Tooltip, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("tooltip-show-custom", "show_custom", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("tooltip-delay", "delay", &["0", "200", "500"], 2)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_custom = example.options.flag("tooltip-show-custom", true);
    let delay = [0u64, 200, 500][example.options.choice("tooltip-delay", 2)];
    let delay_text = format!("延迟 {}ms 后显示", delay);

    let mut content = h_flex()
        .flex_wrap()
        .items_center()
        .gap_4()
        .child(
            Button::new("tooltip-simple")
                .label("悬停查看")
                .tooltip("这是一条简单的提示文本"),
        )
        .child(
            Button::new("tooltip-delay")
                .label(delay_text.clone())
                .tooltip(delay_text)
                .tooltip_show_delay(Duration::from_millis(delay)),
        );
    if show_custom {
        content = content.child(
            div()
                .id("tooltip-target")
                .tooltip(|window, cx| {
                    Tooltip::new("把鼠标移到方块上即可看到提示").build(window, cx)
                })
                .p_3()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .child("自定义触发元素"),
        );
    }

    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "Button::new(..).tooltip(\"文本\") 快捷挂载；通用元素用 .tooltip(|window, cx| Tooltip::new(\"文本\").build(window, cx))。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Tooltip 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("文字提示在悬停时展示补充说明。顶部选项实时切换显示延迟与自定义触发元素。"),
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

crate::component_test!("tooltip");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "tooltip",
            &[("tooltip-show-custom", true)],
            &[("tooltip-delay", &["0", "200", "500"], 2)],
            cx,
        )
        .await;
    }
}
