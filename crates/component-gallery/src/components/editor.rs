//! 代码编辑器（Editor）示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/editor/
//! 要点：`EditorState` 保存文本、语言与行号配置，`Editor::new(&state)` 构建编辑器，
//! `.h(...)` 设置高度，`.readonly(...)` 切换只读。
//! 顶部配置项实时切换只读、边框与显示高度。

use crate::example::ComponentExample;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    input::{Editor, EditorState, TabSize},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("editor-readonly", "readonly", false),
    ("editor-bordered", "bordered", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("editor-height", "height", &["160", "240", "320"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let readonly = example.options.flag("editor-readonly", false);
    let bordered = example.options.flag("editor-bordered", true);
    let height_ix = example.options.choice("editor-height", 1);
    let height = match height_ix {
        0 => 160.,
        2 => 320.,
        _ => 240.,
    };
    let options = example.options_panel(cx, FLAGS, CHOICES);

    // 真实应用中 EditorState 由视图持有，在拥有 Window 的 new() 中创建一次并复用。
    let state = cx.new(|cx| {
        EditorState::new(window, cx)
            .language("rust")
            .line_number(true)
            .folding(true)
            .tab_size(TabSize {
                tab_size: 4,
                hard_tabs: false,
            })
            .default_value("fn main() {\n    println!(\"Hello, GPUI Kit!\");\n}\n")
    });

    let content = v_flex().gap_3().child(
        Editor::new(&state)
            .h(px(height))
            .readonly(readonly)
            .bordered(bordered),
    );

    let tip = format!(
        "最近操作：{}。EditorState 配置语言、行号、折叠与缩进；Editor::new(&state).h(...) 指定显示高度。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Editor 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            "代码编辑器提供语法高亮、行号、折叠与编辑能力，适合展示和编辑源代码。",
                        ),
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

crate::component_test!("editor");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "editor",
            &[("editor-readonly", false), ("editor-bordered", true)],
            &[("editor-height", &["160", "240", "320"], 1)],
            cx,
        )
        .await;
    }
}
