//! Popover 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/popover/
//! 要点：`Popover::new(id)` 创建浮层，`.trigger(...)` 指定触发元素，
//! `.content(...)` 提供每次渲染时构建的内容，`.anchor(...)` 设置弹出方位，`.arrow(true)` 显示箭头。
//! 顶部配置项实时切换箭头与弹出方位。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, button::Button, popover::Popover, v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("popover-arrow", "arrow", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "popover-anchor",
    "anchor",
    &["TopLeft", "TopRight", "BottomLeft", "BottomRight"],
    0,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let arrow = example.options.flag("popover-arrow", true);
    let anchor_index = example.options.choice("popover-anchor", 0);
    let anchor = match anchor_index {
        1 => Anchor::TopRight,
        2 => Anchor::BottomLeft,
        3 => Anchor::BottomRight,
        _ => Anchor::TopLeft,
    };

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let content = Popover::new("popover-demo")
        .anchor(anchor)
        .arrow(arrow)
        .trigger(
            Button::new("popover-trigger")
                .outline()
                .label("打开弹出层")
                .icon(IconName::Info),
        )
        .content(|_, _, _| {
            v_flex()
                .gap_1()
                .child(div().font_semibold().child("弹出层标题"))
                .child(
                    div()
                        .text_sm()
                        .child("点击触发器打开，点击浮层外部区域即可关闭。"),
                )
        });

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Popover 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("弹出层把补充内容附加在触发元素附近，适合展示简要信息或快捷操作，而不离开当前页面。"),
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
                .child("Popover::new(id) 后用 .trigger(...) 指定触发器、.content(...) 提供内容；.arrow(true) 添加指向箭头。"),
        )
}

crate::component_test!("popover");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "popover",
            &[("popover-arrow", true)],
            &[(
                "popover-anchor",
                &["TopLeft", "TopRight", "BottomLeft", "BottomRight"],
                0,
            )],
            cx,
        )
        .await;
    }
}
