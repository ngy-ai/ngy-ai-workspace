//! Badge 徽标
//!
//! 参考：https://gpui-kit.com/zh-CN/component/badge/
//! 要点：`Badge::new().count(n)` 显示计数，`.dot()` 显示红点，`.icon(...)` 显示图标；
//! `.max(n)` 限制计数上限，`Sizable` 控制尺寸。Badge 包裹被标记的元素。
//! 顶部配置项控制第一个徽标的呈现样式与尺寸。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, badge::Badge, h_flex, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("badge-small", "small", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("badge-style", "style", &["Count", "Max", "Dot", "Icon"], 0)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let style = example.options.choice("badge-style", 0);
    let small = example.options.flag("badge-small", false);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let muted = cx.theme().muted;
    let tile = || {
        div()
            .size_12()
            .rounded_lg()
            .flex()
            .items_center()
            .justify_center()
            .bg(muted)
            .child(Icon::new(IconName::Inbox))
    };
    let first = match style {
        1 => Badge::new().count(150).max(99),
        2 => Badge::new().dot(),
        3 => Badge::new().icon(IconName::Check),
        _ => Badge::new().count(5),
    };
    let first = if small { first.small() } else { first };
    let content = h_flex()
        .flex_wrap()
        .items_center()
        .gap_8()
        .child(first.child(tile()))
        .child(Badge::new().count(150).max(99).child(tile()))
        .child(Badge::new().dot().child(tile()))
        .child(Badge::new().icon(IconName::Check).child(tile()))
        .child(Badge::new().count(3).small().child(tile()));

    let tip = format!(
        "最近操作：{}。Badge::new().count(n) 显示计数（0 时隐藏），.dot() 显示红点，.icon(...) 显示图标，.max(n) 限制上限。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Badge 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("徽标叠加在元素右上角，用于展示未读数量、小红点或状态图标。顶部选项实时切换第一个徽标的样式。"),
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

crate::component_test!("badge");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "badge",
            &[("badge-small", false)],
            &[("badge-style", &["Count", "Max", "Dot", "Icon"], 0)],
            cx,
        )
        .await;
    }
}
