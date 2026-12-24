//! TimeField 时间字段示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/time-field/
//! 要点：`TimeFieldState::new(window, cx)` 创建状态，`.precision(...)` / `.hour_cycle(...)` 配置格式；
//! `TimeField::new(&state)` 渲染，分段编辑时、分、秒与 AM/PM。
//! 顶部配置项切换时间精度、小时制与禁用状态。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    time_field::{HourCycle, TimeField, TimeFieldState, TimePrecision},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("time-field-disabled", "disabled", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[
    (
        "time-field-precision",
        "precision",
        &["Minute", "Second"],
        1,
    ),
    ("time-field-cycle", "hour_cycle", &["H23", "H12"], 0),
];

pub(crate) fn render(
    example: &ComponentExample,
    window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let disabled = example.options.flag("time-field-disabled", false);
    let precision = if example.options.choice("time-field-precision", 1) == 0 {
        TimePrecision::Minute
    } else {
        TimePrecision::Second
    };
    let cycle = if example.options.choice("time-field-cycle", 0) == 0 {
        HourCycle::H23
    } else {
        HourCycle::H12
    };

    // 真实用法：state 需要在持有 window 的上下文中构造。
    let time = cx.new(|cx| {
        TimeFieldState::new(window, cx)
            .precision(precision)
            .hour_cycle(cycle)
    });
    let h12 = cx.new(|cx| TimeFieldState::new(window, cx).hour_cycle(HourCycle::H12));
    let content = v_flex()
        .w(px(280.))
        .gap_4()
        .child(TimeField::new(&time).disabled(disabled))
        .child(TimeField::new(&h12).disabled(disabled))
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("上：由配置控制；下：固定 12 小时制含 AM/PM。用左右方向键在分段间移动。"),
        );

    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "TimeFieldState::new(window, cx).precision(TimePrecision::Second) 创建状态；.hour_cycle(HourCycle::H12) 切换 12 小时制；TimeField::new(&state) 渲染。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("TimeField 时间字段"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("时间字段用于编辑一天中的时间，支持时、分、秒分段与 12/24 小时制。顶部选项实时切换精度与小时制。"),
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

crate::component_test!("time-field");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "time-field",
            &[("time-field-disabled", false)],
            &[
                ("time-field-precision", &["Minute", "Second"], 1),
                ("time-field-cycle", &["H23", "H12"], 0),
            ],
            cx,
        )
        .await;
    }
}
