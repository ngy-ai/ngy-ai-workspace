//! Button 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/button/
//! 要点：`.primary()/.outline()/.ghost()` 设置外观，`.on_click(...)` 处理命令；
//! 顶部配置项实时切换外观变体、加载态、紧凑尺寸与下拉箭头。

use crate::example::ComponentExample;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("button-loading", "loading", false),
    ("button-compact", "compact", false),
    ("button-caret", "dropdown_caret", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "button-variant",
    "variant",
    &["Default", "Primary", "Outline", "Ghost", "Danger"],
    1,
)];

fn demo_button(
    id: &'static str,
    label: &'static str,
    variant: usize,
    loading: bool,
    compact: bool,
    caret: bool,
    cx: &mut Context<ComponentExample>,
) -> Button {
    let mut button = match variant {
        1 => Button::new(id).primary(),
        2 => Button::new(id).outline(),
        3 => Button::new(id).ghost(),
        4 => Button::new(id).danger(),
        _ => Button::new(id),
    }
    .label(label);
    if loading {
        button = button.loading(true);
    }
    if compact {
        button = button.compact();
    }
    if caret {
        button = button.dropdown_caret(true);
    }
    button.on_click(cx.listener(move |this, _, _, cx| {
        this.last_action = Some(label.to_string());
        cx.notify();
    }))
}

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let variant = example.options.choice("button-variant", 1);
    let loading = example.options.flag("button-loading", false);
    let compact = example.options.flag("button-compact", false);
    let caret = example.options.flag("button-caret", false);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let content = h_flex()
        .flex_wrap()
        .gap_3()
        .child(demo_button(
            "demo-primary",
            "主要操作",
            variant,
            loading,
            compact,
            caret,
            cx,
        ))
        .child(demo_button(
            "demo-default",
            "普通操作",
            variant,
            loading,
            compact,
            caret,
            cx,
        ))
        .child(demo_button(
            "demo-outline",
            "描边按钮",
            variant,
            loading,
            compact,
            caret,
            cx,
        ))
        .child(demo_button(
            "demo-ghost",
            "轻量按钮",
            variant,
            loading,
            compact,
            caret,
            cx,
        ));
    let tip = format!(
        "最近点击：{}。Button::new(id) 创建按钮，.primary()/.outline()/.ghost() 设置外观，.on_click(...) 处理命令。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Button 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("按钮用于触发命令与确认操作，不同 variant 表达不同的操作权重。顶部选项实时切换按钮状态与外观。"),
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

crate::component_test!("button");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "button",
            &[
                ("button-loading", false),
                ("button-compact", false),
                ("button-caret", false),
            ],
            &[(
                "button-variant",
                &["Default", "Primary", "Outline", "Ghost", "Danger"],
                1,
            )],
            cx,
        )
        .await;
    }
}
