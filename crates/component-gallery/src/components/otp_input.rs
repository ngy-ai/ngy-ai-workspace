//! OtpInput 验证码输入示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/otp-input/
//! 要点：`OtpState::new(length, window, cx)` 创建状态，`.default_value(...)` 设置初始值；
//! `OtpInput::new(&state).groups(n)` 渲染并分组，`.masked(...)` 掩码显示。
//! 顶部配置项实时切换掩码、分组数量与语义尺寸。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    input::{OtpInput, OtpState},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("otp-input-masked", "masked", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[
    ("otp-input-groups", "groups", &["1", "2", "3"], 1),
    ("otp-input-size", "size", &["Small", "Medium", "Large"], 2),
];

pub(crate) fn render(
    example: &ComponentExample,
    window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let masked = example.options.flag("otp-input-masked", false);
    let group_index = example.options.choice("otp-input-groups", 1);
    let size_index = example.options.choice("otp-input-size", 2);
    let groups = group_index + 1;

    let options = example.options_panel(cx, FLAGS, CHOICES);

    // 真实用法：state 需要在持有 window 的上下文中构造。
    let state = cx.new(|cx| {
        OtpState::new(6, window, cx)
            .default_value("123456")
            .masked(masked)
    });
    let mut input = OtpInput::new(&state).groups(groups);
    input = match size_index {
        0 => input.small(),
        2 => input.large(),
        _ => input,
    };
    let content = v_flex().w_full().gap_4().child(input).child(
        div()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(format!("当前验证码：{}", state.read(cx).value())),
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("OtpInput 验证码输入"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("验证码输入用于填写短信或认证器的一次性密码，输入一位后自动聚焦下一格。"),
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
                .child("OtpState::new(length, window, cx).default_value(...) 创建状态；OtpInput::new(&state).groups(2) 渲染并分组；.masked(true) 掩码显示。"),
        )
}

crate::component_test!("otp-input");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "otp-input",
            &[("otp-input-masked", false)],
            &[
                ("otp-input-groups", &["1", "2", "3"], 1),
                ("otp-input-size", &["Small", "Medium", "Large"], 2),
            ],
            cx,
        )
        .await;
    }
}
