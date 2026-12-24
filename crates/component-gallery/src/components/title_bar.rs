//! TitleBar 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/title-bar/
//! 要点：`TitleBar::new()` 创建自定义标题栏，`.child(...)` 放入标题与工具控件；
//! `TitleBar::window_options()` 提供与之配套的 WindowOptions，`.window_controls(false)` 隐藏系统窗口按钮。
//! 顶部配置项切换系统窗口按钮与工具控件。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, StyledExt as _, TitleBar,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("title-bar-window-controls", "window_controls", false),
    ("title-bar-show-tools", "show_tools", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let window_controls = example.options.flag("title-bar-window-controls", false);
    let show_tools = example.options.flag("title-bar-show-tools", true);

    let mut bar = TitleBar::new().window_controls(window_controls).child(
        h_flex()
            .items_center()
            .gap_2()
            .child(Icon::new(IconName::AppWindow))
            .child(div().font_semibold().child("文档编辑器")),
    );
    if show_tools {
        bar = bar.child(
            h_flex()
                .ml_auto()
                .gap_1()
                .child(
                    Button::new("titlebar-search")
                        .ghost()
                        .icon(IconName::Search),
                )
                .child(
                    Button::new("titlebar-more")
                        .ghost()
                        .icon(IconName::Ellipsis),
                ),
        );
    }
    // 标题栏通常置于窗口顶部；这里以带边框的容器展示其结构。
    let content = h_flex()
        .border_1()
        .border_color(cx.theme().border)
        .rounded_lg()
        .child(bar);

    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "TitleBar::new() 后用 .child(...) 放入内容；创建窗口时用 TitleBar::window_options() 作为 WindowOptions 基础。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("TitleBar 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("标题栏承载窗口标题与常用控件。顶部选项实时切换系统窗口按钮与工具控件。"),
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

crate::component_test!("title-bar");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "title-bar",
            &[
                ("title-bar-window-controls", false),
                ("title-bar-show-tools", true),
            ],
            &[],
            cx,
        )
        .await;
    }
}
