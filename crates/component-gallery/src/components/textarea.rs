//! Textarea 文本域示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/textarea/
//! 要点：`TextareaState::new(window, cx).rows(n).placeholder(...)` 创建状态；
//! `Textarea::new(&state)` 渲染，`.auto_grow(min, max)` 自动增高，`.h(...)` 固定高度。
//! 顶部配置项切换行数、边框与禁用状态。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    input::{Textarea, TextareaState},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("textarea-bordered", "bordered", true),
    ("textarea-disabled", "disabled", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[("textarea-rows", "rows", &["2", "4", "6"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let bordered = example.options.flag("textarea-bordered", true);
    let disabled = example.options.flag("textarea-disabled", false);
    let rows = [2usize, 4, 6][example.options.choice("textarea-rows", 1)];

    // 真实用法：state 需要在持有 window 的上下文中构造。
    let notes = cx.new(|cx| {
        TextareaState::new(window, cx)
            .rows(rows)
            .placeholder("请输入备注信息...")
    });
    let content = v_flex()
        .w_full()
        .gap_3()
        .child(
            Textarea::new(&notes)
                .h(px(120.))
                .bordered(bordered)
                .disabled(disabled),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!("当前内容：{}", notes.read(cx).value())),
        );

    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "TextareaState::new(window, cx).rows(n) 创建状态；Textarea::new(&state) 渲染；.auto_grow(min, max) 自动增高。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Textarea 文本域"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("文本域用于输入和编辑多行文本，支持固定行数与自动增高。顶部选项实时切换行数、边框与禁用状态。"),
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

crate::component_test!("textarea");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "textarea",
            &[("textarea-bordered", true), ("textarea-disabled", false)],
            &[("textarea-rows", &["2", "4", "6"], 1)],
            cx,
        )
        .await;
    }
}
