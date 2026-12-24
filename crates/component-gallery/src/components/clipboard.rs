//! 剪贴板（Clipboard）示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/clipboard/
//! 要点：`Clipboard::new(id)` 创建复制按钮，`.value(...)` 设置要复制的文本，
//! `.label(...)/.tooltip(...)` 设置外观，`.on_copied(...)` 在复制完成后回调。
//! 顶部配置项控制提示文案与动态取值按钮是否显示。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, clipboard::Clipboard, h_flex, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("clipboard-tooltip", "tooltip", true),
    ("clipboard-dynamic", "dynamic", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let tooltip = example.options.flag("clipboard-tooltip", true);
    let dynamic = example.options.flag("clipboard-dynamic", true);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let url = "https://gpui-kit.com/zh-CN/component/clipboard/";
    let mut first = Clipboard::new("copy-url").value(url).label("复制");
    if tooltip {
        first = first.tooltip("复制链接");
    }
    first = first.on_copied(|_, _, _| {});

    let mut content = h_flex()
        .items_center()
        .gap_3()
        .child(div().text_sm().child(url))
        .child(first);
    if dynamic {
        content = content.child(
            Clipboard::new("copy-dynamic")
                .label("复制动态值")
                .value_fn(|_, _| "点击时才计算的动态文本".into())
                .on_copied(|_, _, _| {}),
        );
    }

    let tip = format!(
        "最近操作：{}。点击后按钮图标会短暂变为对勾；.value_fn(...) 可在点击时才计算要复制的文本。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Clipboard 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("剪贴板组件提供一个一键复制按钮，复制成功后自动反馈，并支持动态取值。顶部选项实时切换提示与动态按钮。"),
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

crate::component_test!("clipboard");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "clipboard",
            &[("clipboard-tooltip", true), ("clipboard-dynamic", true)],
            &[],
            cx,
        )
        .await;
    }
}
