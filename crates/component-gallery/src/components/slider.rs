//! Slider 滑块示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/slider/
//! 要点：`SliderState::new().min(...).max(...).default_value(...)` 创建状态（无需 window）；
//! `Slider::new(&state)` 渲染，`.horizontal()/.vertical()` 切换方向，`.reverse()` 反转填充。
//! 顶部配置项切换方向与填充方向。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    slider::{Slider, SliderState},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("slider-reverse", "reverse", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "slider-orientation",
    "orientation",
    &["Horizontal", "Vertical"],
    0,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let reverse = example.options.flag("slider-reverse", false);
    let orientation = example.options.choice("slider-orientation", 0);
    let state = cx.new(|_| SliderState::new().min(0.).max(100.).default_value(40.));
    let value = state.read(cx).value().end();
    let mut slider = if orientation == 1 {
        Slider::new(&state).vertical().w_full()
    } else {
        Slider::new(&state).horizontal().w_full()
    };
    if reverse {
        slider = slider.reverse();
    }
    let content = v_flex().w_full().gap_4().child(slider).child(
        div()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(format!("当前值：{:.0}", value)),
    );
    let tip = "SliderState::new().min(0.).max(100.).default_value(40.) 创建状态；Slider::new(&state) 渲染；.vertical() 切换为竖向。";
    let options = example.options_panel(cx, FLAGS, CHOICES);

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Slider 滑块"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("滑块用于在连续区间内选取数值，支持拖动和键盘步进。"),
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

crate::component_test!("slider");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "slider",
            &[("slider-reverse", false)],
            &[("slider-orientation", &["Horizontal", "Vertical"], 0)],
            cx,
        )
        .await;
    }
}
