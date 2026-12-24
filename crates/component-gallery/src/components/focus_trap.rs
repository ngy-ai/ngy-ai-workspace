//! FocusTrap 焦点陷阱示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/focus-trap/
//! 要点：`FocusTrapElement::focus_trap(id, &handle)` 把容器变成焦点陷阱，
//! Tab / Shift-Tab 在容器内循环；`Dialog` 与 `Sheet` 已内置该能力。
//! 顶部配置项实时切换陷阱启用状态与容器内按钮数量。

use crate::example::ComponentExample;
use gpui_kit::component::{
    ActiveTheme as _, FocusTrapElement, StyledExt as _, button::Button, h_flex, v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("focus-trap-enabled", "enabled", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("focus-trap-buttons", "buttons", &["2", "3", "4"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let enabled = example.options.flag("focus-trap-enabled", true);
    let buttons = example.options.choice("focus-trap-buttons", 1) + 2;
    let options = example.options_panel(cx, FLAGS, CHOICES);

    let container_handle = cx.focus_handle();
    let mut row = h_flex().gap_3();
    for index in 1..=buttons {
        let id = SharedString::from(format!("trap-{index}"));
        let label = SharedString::from(format!("按钮 {index}"));
        row = row.child(Button::new(id).label(label));
    }
    let trap = v_flex()
        .gap_3()
        .p_6()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("在下方容器内连续按 Tab：焦点会在按钮之间循环，不会逃逸到外部。"),
        )
        .child(row);
    let content = if enabled {
        trap.focus_trap("demo-focus-trap", &container_handle)
            .into_any_element()
    } else {
        trap.into_any_element()
    };
    let tip = "引入 FocusTrapElement；cx.focus_handle() 创建容器句柄；.focus_trap(id, &handle) 启用陷阱。Dialog/Sheet 已内置，无需手动调用。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("FocusTrap 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("焦点陷阱把键盘导航限制在容器内，常用于模态对话框、侧边面板等需要隔离焦点的场景。"),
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

crate::component_test!("focus-trap");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "focus-trap",
            &[("focus-trap-enabled", true)],
            &[("focus-trap-buttons", &["2", "3", "4"], 1)],
            cx,
        )
        .await;
    }
}
