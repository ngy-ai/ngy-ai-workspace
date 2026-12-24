//! Select 选择器示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/select/
//! 要点：`SelectState::new(items, Some(IndexPath::default()), window, cx)` 创建状态；
//! `Select::new(&state)` 渲染，`.placeholder(...)` 占位，`.cleanable(true)` 允许清除。
//! 顶部配置项实时切换清除能力与禁用状态。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, select::Select, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("select-cleanable", "cleanable", false),
    ("select-disabled", "disabled", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let cleanable = example.options.flag("select-cleanable", false);
    let disabled = example.options.flag("select-disabled", false);
    let selected = format!("{:?}", example.select.read(cx).selected_value());
    let content = v_flex()
        .w(px(280.))
        .gap_3()
        .child(
            Select::new(&example.select)
                .placeholder("请选择一种水果")
                .cleanable(cleanable)
                .disabled(disabled),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!("当前选择：{}", selected)),
        );
    let tip = format!(
        "最近操作：{}。SelectState::new(items, Some(IndexPath::default()), window, cx) 创建状态，Select::new(&state) 渲染，state.selected_value() 读取选中值。",
        example.last_action.as_deref().unwrap_or("无")
    );
    let options = example.options_panel(cx, FLAGS, CHOICES);

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Select 选择器"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("选择器从下拉列表中选取一个选项，状态由 SelectState 持有。"),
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

crate::component_test!("select");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "select",
            &[("select-cleanable", false), ("select-disabled", false)],
            &[],
            cx,
        )
        .await;
    }
}
