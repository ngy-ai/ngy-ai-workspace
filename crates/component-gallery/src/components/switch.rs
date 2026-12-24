//! Switch 开关示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/switch/
//! 要点：`.checked(bool)` 提供当前状态，`.on_change(...)` 收到 &bool 请求；
//! `.label(...)` 设置文案，`.label_side(Side::Left)` 调整文案位置，`.disabled(true)` 禁用。
//! 顶部配置项切换主开关的文案位置与禁用状态。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Side, switch::Switch, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("switch-disabled", "disabled", false),
    ("switch-label-left", "label_left", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let disabled = example.options.flag("switch-disabled", false);
    let label_left = example.options.flag("switch-label-left", false);

    let mut primary = Switch::new("demo-switch")
        .label("启用消息通知")
        .checked(example.switch)
        .on_change(cx.listener(|this, checked, _, cx| {
            this.switch = *checked;
            this.last_action = Some(format!("通知已{}", if *checked { "开启" } else { "关闭" }));
            cx.notify();
        }));
    if label_left {
        primary = primary.label_side(Side::Left);
    }
    if disabled {
        primary = primary.disabled(true);
    }

    let content = v_flex()
        .w_full()
        .gap_4()
        .child(primary)
        .child(
            Switch::new("demo-switch-left")
                .label("文案在左侧")
                .label_side(Side::Left)
                .checked(true),
        )
        .child(
            Switch::new("demo-switch-disabled")
                .label("禁用开关")
                .checked(true)
                .disabled(true),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "当前状态：{}",
                    if example.switch { "开启" } else { "关闭" }
                )),
        );
    let tip = format!(
        "最近点击：{}。Switch::new(id) 创建开关，.checked(bool) 提供受控状态，.on_change(...) 收到 &bool；.label_side(...) 可将文案放到轨道左侧。",
        example.last_action.as_deref().unwrap_or("无")
    );
    let options = example.options_panel(cx, FLAGS, CHOICES);

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Switch 开关"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("开关用于切换立即生效的状态，例如通知、深色模式等设置项。"),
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

crate::component_test!("switch");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "switch",
            &[("switch-disabled", false), ("switch-label-left", false)],
            &[],
            cx,
        )
        .await;
    }
}
