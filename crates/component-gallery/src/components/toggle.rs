//! Toggle 切换按钮示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/toggle/
//! 要点：`Toggle::new(id)` 创建按钮，`.checked(bool)` 提供选中状态，
//! `.on_click(...)` 收到新的 `&bool`，`ToggleVariants` 提供 `.ghost()/.outline()`。
//! 顶部配置项切换外观变体与禁用状态。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Toggle, ToggleVariants as _},
    h_flex, v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("toggle-disabled", "disabled", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("toggle-variant", "variant", &["Ghost", "Outline"], 0)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let disabled = example.options.flag("toggle-disabled", false);
    let variant = example.options.choice("toggle-variant", 0);

    let mut basic = Toggle::new("toggle-basic")
        .label("启用编辑模式")
        .checked(example.switch)
        .on_click(cx.listener(|this, checked, _, cx| {
            this.switch = *checked;
            this.last_action = Some(format!("编辑模式：{}", if *checked { "开" } else { "关" }));
            cx.notify();
        }));
    if variant == 1 {
        basic = basic.outline();
    } else {
        basic = basic.ghost();
    }
    basic = basic.disabled(disabled);

    let content = v_flex()
        .gap_4()
        .child(basic)
        .child(
            h_flex()
                .gap_3()
                .child(
                    Toggle::new("toggle-outline")
                        .outline()
                        .icon(IconName::Check)
                        .label("描边样式")
                        .checked(true),
                )
                .child(
                    Toggle::new("toggle-ghost")
                        .ghost()
                        .icon(IconName::Settings)
                        .label("轻量样式"),
                ),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "编辑模式：{}；最近操作：{}",
                    if example.switch { "开启" } else { "关闭" },
                    example.last_action.as_deref().unwrap_or("无")
                )),
        );

    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "Toggle::new(id) 创建按钮；.checked(bool) 设置状态；.on_click(...) 收到 &bool；.outline()/.ghost() 切换外观。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Toggle 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Toggle 表示一组互斥选项中的开关状态。顶部选项实时切换外观变体与禁用状态。"),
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

crate::component_test!("toggle");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "toggle",
            &[("toggle-disabled", false)],
            &[("toggle-variant", &["Ghost", "Outline"], 0)],
            cx,
        )
        .await;
    }
}
