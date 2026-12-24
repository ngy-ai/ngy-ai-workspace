//! NumberInput 数字输入示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/number-input/
//! 要点：`NumberInput::new(&state)` 复用 `Entity<InputState>` 渲染数字输入；
//! 内置增减按钮，`.stepper(false)` 可隐藏按钮，`.suffix(...)` 添加后缀单位。
//! 顶部配置项实时切换增减按钮与后缀单位。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, input::NumberInput, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("number-input-stepper", "stepper", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("number-input-suffix", "suffix", &["无", "元", "kg", "%"], 0)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let stepper = example.options.flag("number-input-stepper", true);
    let suffix_index = example.options.choice("number-input-suffix", 0);
    let suffix = ["无", "元", "kg", "%"][suffix_index];

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let value = example.input.read(cx).value().to_string();
    let mut input = NumberInput::new(&example.input)
        .placeholder("0")
        .stepper(stepper);
    if suffix_index > 0 {
        input = input.suffix(div().text_sm().child(suffix));
    }
    let content = v_flex().w(px(260.)).gap_3().child(input).child(
        div()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(format!(
                "当前值：{}",
                if value.is_empty() {
                    "（空）"
                } else {
                    &value
                }
            )),
    );
    let tip = format!(
        "最近操作：{}。NumberInput::new(&state) 复用 InputState，内置增减按钮；.stepper(true/false) 控制按钮显隐，.suffix(...) 添加单位。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_xl()
                        .font_semibold()
                        .child("NumberInput 数字输入"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("数字输入用于录入数值，提供增减按钮与键盘上下键步进。"),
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

crate::component_test!("number-input");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "number-input",
            &[("number-input-stepper", true)],
            &[("number-input-suffix", &["无", "元", "kg", "%"], 0)],
            cx,
        )
        .await;
    }
}
