//! StatusBar 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/status-bar/
//! 要点：`StatusBar::new()` 创建状态栏，`.left(...)`/`.right(...)` 把元素固定在两端，
//! `.child(...)` 添加到中间区域；各区域可放文本、图标、幽灵按钮或分隔符。
//! 顶部配置项切换左侧图标与右侧操作按钮。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon,
    button::{Button, ButtonVariants as _},
    status_bar::StatusBar,
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("status-bar-left-icon", "left_icon", true),
    ("status-bar-right-action", "right_action", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let left_icon = example.options.flag("status-bar-left-icon", true);
    let right_action = example.options.flag("status-bar-right-action", true);

    let mut status_bar = StatusBar::new();
    if left_icon {
        status_bar =
            status_bar.left(Icon::new(IconName::CircleCheck).text_color(cx.theme().success));
    }
    status_bar = status_bar.left("已保存").left("Ln 1, Col 1").child("UTF-8");
    if right_action {
        status_bar = status_bar.right(
            Button::new("statusbar-refresh")
                .ghost()
                .icon(IconName::RefreshCw),
        );
    }
    status_bar = status_bar.right("就绪");

    let content = v_flex().gap_3().child(status_bar);
    let tip = "StatusBar::new() 后用 .left(...)/.right(...) 固定两端，.child(...) 填充中间；两端同时存在时中间区域居中。";
    let options = example.options_panel(cx, FLAGS, CHOICES);

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("StatusBar 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("状态栏通常位于窗口或面板底部，用一行紧凑信息展示当前状态与上下文操作。"),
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

crate::component_test!("status-bar");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "status-bar",
            &[
                ("status-bar-left-icon", true),
                ("status-bar-right-action", true),
            ],
            &[],
            cx,
        )
        .await;
    }
}
