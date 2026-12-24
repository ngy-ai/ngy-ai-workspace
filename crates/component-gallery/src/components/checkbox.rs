//! Checkbox 复选框示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/checkbox/
//! 要点：`.checked(bool)` 由所有者提供受控状态，`.on_change(...)` 收到 &bool 请求；
//! `.label(...)` 设置文案，`.indeterminate(true)` 显示半选，`.disabled(true)` 禁用。
//! 顶部配置项控制半选与禁用复选框的状态。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, checkbox::Checkbox, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("checkbox-indeterminate", "indeterminate", true),
    ("checkbox-disabled", "disabled", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let indeterminate = example.options.flag("checkbox-indeterminate", true);
    let disabled = example.options.flag("checkbox-disabled", true);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let content = v_flex()
        .w_full()
        .gap_3()
        .child(
            Checkbox::new("demo-checkbox")
                .label("我已阅读并同意服务条款")
                .checked(example.checkbox)
                .on_change(cx.listener(|this, checked, _, cx| {
                    this.checkbox = *checked;
                    cx.notify();
                })),
        )
        .child(
            Checkbox::new("demo-checkbox-mixed")
                .label("部分选中（半选）")
                .checked(true)
                .indeterminate(indeterminate),
        )
        .child(
            Checkbox::new("demo-checkbox-disabled")
                .label("不可勾选")
                .disabled(disabled),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "当前状态：{}",
                    if example.checkbox {
                        "已勾选"
                    } else {
                        "未勾选"
                    }
                )),
        );
    let tip = format!(
        "最近点击：{}。Checkbox::new(id) 创建复选框，.checked(bool) 提供受控状态，.on_change(...) 收到新的选中值；.indeterminate(true) 显示半选。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Checkbox 复选框"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("复选框用于在一组彼此独立的选项中进行多项选择。顶部选项实时切换半选与禁用状态。"),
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

crate::component_test!("checkbox");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "checkbox",
            &[
                ("checkbox-indeterminate", true),
                ("checkbox-disabled", true),
            ],
            &[],
            cx,
        )
        .await;
    }
}
