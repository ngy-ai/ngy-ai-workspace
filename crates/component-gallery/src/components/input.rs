//! Input 输入框示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/input/
//! 要点：state 由 `InputState` 持有，`Input::new(&state)` 渲染；
//! `.placeholder(...)` 设置占位文案，`state.value()` 读取内容，可配合 `.prefix(...) / .suffix(...)`。
//! 顶部配置项实时切换禁用、只读与外观边框。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, input::Input, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("input-disabled", "disabled", false),
    ("input-readonly", "readonly", false),
    ("input-appearance", "appearance", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let disabled = example.options.flag("input-disabled", false);
    let readonly = example.options.flag("input-readonly", false);
    let appearance = example.options.flag("input-appearance", true);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let value = example.input.read(cx).value().to_string();
    let content = v_flex()
        .w_full()
        .gap_3()
        .child(
            Input::new(&example.input)
                .disabled(disabled)
                .readonly(readonly)
                .appearance(appearance),
        )
        .child(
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
        "最近操作：{}。InputState::new(window, cx).placeholder(...) 创建状态，Input::new(&state) 渲染，state.value() 读取内容。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Input 输入框"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("输入框用于采集单行文本，编辑状态与视图解耦，由 InputState 持有。顶部选项实时切换禁用、只读与外观。"),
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

crate::component_test!("input");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "input",
            &[
                ("input-disabled", false),
                ("input-readonly", false),
                ("input-appearance", true),
            ],
            &[],
            cx,
        )
        .await;
    }
}
