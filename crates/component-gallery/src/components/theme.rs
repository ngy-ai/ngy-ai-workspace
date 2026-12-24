//! Theme 主题示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/theme/
//! 要点：`ActiveTheme` 提供 `cx.theme()` 读取颜色、圆角与字号；
//! `ThemeRegistry::watch_dir` 加载外部主题，`Theme::update` 应用配置。
//! 顶部配置项切换主题信息展示与高亮色板。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("theme-show-meta", "show_meta", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "theme-highlight",
    "highlight",
    &["primary", "accent", "red", "green", "blue", "yellow"],
    0,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_meta = example.options.flag("theme-show-meta", true);
    let highlight = example.options.choice("theme-highlight", 0);

    let theme = cx.theme();
    let colors = [
        ("primary", theme.primary),
        ("accent", theme.accent),
        ("red", theme.red),
        ("green", theme.green),
        ("blue", theme.blue),
        ("yellow", theme.yellow),
    ];
    let mut content = v_flex().gap_4();
    if show_meta {
        content = content.child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(format!(
                    "当前模式：{}；圆角：{:?}；字号：{:?}",
                    if theme.mode.is_dark() {
                        "深色"
                    } else {
                        "浅色"
                    },
                    theme.radius,
                    theme.font_size
                )),
        );
    }
    content = content.child(
        h_flex()
            .flex_wrap()
            .gap_4()
            .children(
                colors
                    .into_iter()
                    .enumerate()
                    .map(|(index, (name, color))| {
                        let swatch = div()
                            .size_12()
                            .rounded(theme.radius)
                            .bg(color)
                            .border_1()
                            .border_color(if index == highlight {
                                theme.foreground
                            } else {
                                theme.border
                            });
                        let mut item = v_flex()
                            .gap_2()
                            .items_center()
                            .child(swatch)
                            .child(div().text_xs().child(name));
                        if index == highlight {
                            item = item.child(div().text_xs().child("已高亮"));
                        }
                        item
                    }),
            ),
    );

    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "引入 ActiveTheme as _；cx.theme().primary/background/foreground 读取颜色；cx.theme().tokens 获取完整 token；ThemeRegistry 加载外部主题。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Theme 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("所有组件都从当前主题读取颜色与排版 token。顶部选项切换主题信息展示与高亮色板。"),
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

crate::component_test!("theme");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "theme",
            &[("theme-show-meta", true)],
            &[(
                "theme-highlight",
                &["primary", "accent", "red", "green", "blue", "yellow"],
                0,
            )],
            cx,
        )
        .await;
    }
}
