//! Stepper 步骤条示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/stepper/
//! 要点：`Stepper::new(id).item(StepperItem::new().child(...))` 添加步骤；
//! `.selected_index(n)` 控制当前步骤，`.on_click(...)` 收到步骤索引 &usize。
//! 顶部配置项切换布局方向与当前步骤（默认跟随标签页）。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    stepper::{Stepper, StepperItem},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("stepper-vertical", "vertical", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "stepper-step",
    "step",
    &["Auto", "Step 1", "Step 2", "Step 3"],
    0,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let vertical = example.options.flag("stepper-vertical", false);
    let step = example.options.choice("stepper-step", 0);
    let selected = match step {
        1 => 0,
        2 => 1,
        3 => 2,
        _ => example.active_tab.min(2),
    };
    let mut stepper = Stepper::new("demo-stepper").selected_index(selected);
    if vertical {
        stepper = stepper.vertical();
    }
    let content = v_flex()
        .w_full()
        .gap_4()
        .child(
            stepper
                .item(StepperItem::new().child("购物车"))
                .item(StepperItem::new().child("填写订单"))
                .item(StepperItem::new().child("完成支付"))
                .on_click(cx.listener(|this, ix, _, cx| {
                    this.last_action = Some(format!("跳转到步骤 {}", ix + 1));
                    cx.notify();
                })),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!("当前步骤：{}", selected + 1)),
        );
    let tip = format!(
        "最近点击：{}。Stepper::new(id).item(StepperItem::new().child(...)) 添加步骤，.selected_index(n) 控制当前步骤，.on_click(...) 收到 &usize。",
        example.last_action.as_deref().unwrap_or("无")
    );
    let options = example.options_panel(cx, FLAGS, CHOICES);

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Stepper 步骤条"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("步骤条引导用户按序完成流程，并展示当前所处阶段。"),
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

crate::component_test!("stepper");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "stepper",
            &[("stepper-vertical", false)],
            &[("stepper-step", &["Auto", "Step 1", "Step 2", "Step 3"], 0)],
            cx,
        )
        .await;
    }
}
