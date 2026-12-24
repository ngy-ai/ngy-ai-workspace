//! Marker 标记
//!
//! 参考：https://gpui-kit.com/zh-CN/component/marker/
//! 要点：`Marker::new()` 创建行标记，`.with_variant(MarkerVariant::Separator)` 添加分隔线，
//! `.content(MarkerContent::new().text(...))` 设置文本，`.loading(true)` 显示加载效果，
//! `.icon(MarkerIcon::new()...)` 添加图标。
//! 顶部配置项实时切换图标、加载效果与对齐方式。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon,
    marker::{Marker, MarkerAlignment, MarkerContent, MarkerIcon, MarkerVariant},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("marker-icon", "show_icon", true),
    ("marker-loading", "loading", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "marker-alignment",
    "alignment",
    &["Start", "Center", "End"],
    1,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_icon = example.options.flag("marker-icon", true);
    let loading = example.options.flag("marker-loading", true);
    let alignment = match example.options.choice("marker-alignment", 1) {
        0 => MarkerAlignment::Start,
        1 => MarkerAlignment::Center,
        _ => MarkerAlignment::End,
    };

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let mut first = Marker::new();
    if show_icon {
        first = first.icon(MarkerIcon::new().child(Icon::new(IconName::CircleCheck)));
    }
    first = first.content(MarkerContent::new().text("任务已完成"));

    let mut thinking = Marker::new().id("thinking-marker").alignment(alignment);
    if loading {
        thinking = thinking.loading(true);
    }
    thinking = thinking.content(MarkerContent::new().text("正在思考..."));

    let content = v_flex()
        .gap_5()
        .child(first)
        .child(
            Marker::new()
                .with_variant(MarkerVariant::Separator)
                .content(MarkerContent::new().text("今天")),
        )
        .child(
            Marker::new()
                .with_variant(MarkerVariant::Border)
                .content(MarkerContent::new().text("带下边框的标记")),
        )
        .child(thinking);

    let tip = "Marker::new() 创建标记，.with_variant(...) 设置样式，.content(MarkerContent::new().text(...)) 设置文本，.loading(true) 显示加载。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Marker 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("标记用于展示对话状态或系统提示等紧凑行，支持图标、分隔线、边框和加载效果。顶部选项实时切换图标、加载与对齐。"),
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

crate::component_test!("marker");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "marker",
            &[("marker-icon", true), ("marker-loading", true)],
            &[("marker-alignment", &["Start", "Center", "End"], 1)],
            cx,
        )
        .await;
    }
}
