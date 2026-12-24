//! Progress 进度条
//!
//! 参考：https://gpui-kit.com/zh-CN/component/progress/
//! 要点：`Progress::new("id").value(45.0)` 设置百分比（0-100），`.loading(true)` 显示不确定态，
//! `.color(...)` 自定义颜色，`Sizable` 控制高度；`ProgressCircle` 提供环形进度。
//! 顶部配置项实时切换不确定态、语义尺寸与高亮颜色。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, h_flex,
    progress::{Progress, ProgressCircle},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("progress-config-loading", "loading", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[
    ("progress-size", "size", &["Small", "Medium", "Large"], 1),
    (
        "progress-color",
        "color",
        &["默认", "主色", "成功", "警告"],
        0,
    ),
];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let loading = example.options.flag("progress-config-loading", false);
    let size_index = example.options.choice("progress-size", 1);
    let color_index = example.options.choice("progress-color", 0);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let desc = |text: &'static str| {
        div()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(text)
    };
    let mut first = Progress::new("progress-1").value(35.0);
    if loading {
        first = first.loading(true);
    }
    first = match size_index {
        0 => first.small(),
        2 => first.large(),
        _ => first,
    };
    first = match color_index {
        1 => first.color(cx.theme().primary),
        2 => first.color(cx.theme().success),
        3 => first.color(cx.theme().warning),
        _ => first,
    };
    let content = v_flex()
        .gap_6()
        .child(
            v_flex()
                .gap_2()
                .child(desc("确定性进度"))
                .child(first)
                .child(
                    Progress::new("progress-2")
                        .value(70.0)
                        .color(cx.theme().success),
                )
                .child(Progress::new("progress-3").value(100.0).small()),
        )
        .child(
            v_flex()
                .gap_2()
                .child(desc("不确定态（加载中）"))
                .child(Progress::new("progress-loading").loading(true)),
        )
        .child(
            v_flex()
                .gap_2()
                .child(desc("环形进度 ProgressCircle"))
                .child(
                    h_flex()
                        .items_center()
                        .gap_8()
                        .child(
                            ProgressCircle::new("circle-1")
                                .value(65.0)
                                .size_12()
                                .child("65%"),
                        )
                        .child(ProgressCircle::new("circle-2").loading(true).size_12()),
                ),
        );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Progress 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("进度条用于表达任务完成比例，支持确定性进度、不确定态与环形样式。"),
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
                .child("Progress::new(\"id\").value(45.0) 设置百分比，.loading(true) 不确定态，.color(...) 设颜色，ProgressCircle 为环形。"),
        )
}

crate::component_test!("progress");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "progress",
            &[("progress-config-loading", false)],
            &[
                ("progress-size", &["Small", "Medium", "Large"], 1),
                ("progress-color", &["默认", "主色", "成功", "警告"], 0),
            ],
            cx,
        )
        .await;
    }
}
