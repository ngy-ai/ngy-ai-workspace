//! Diff 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/diff/
//! 要点：`DiffFile::parse(patch)` 解析 unified patch，`DiffState::new(files, cx)` 持有状态，
//! `Diff::new(&state)` 渲染；支持行号、语法高亮、折叠与 Unified/Split 模式。
//! 顶部配置项实时切换行号、变更背景与视图高度。

use crate::example::ComponentExample;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    diff::{Diff, DiffFile, DiffState},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("diff-line-number", "line_number", true),
    ("diff-change-background", "change_background", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("diff-height", "height", &["160", "220", "300"], 1)];

const PATCH: &str = "--- a/src/main.rs\n+++ b/src/main.rs\n@@ -1,3 +1,3 @@\n fn main() {\n-    run();\n+    run_app();\n }\n";

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let line_number = example.options.flag("diff-line-number", true);
    let change_background = example.options.flag("diff-change-background", true);
    let height_ix = example.options.choice("diff-height", 1);
    let height = match height_ix {
        0 => 160.,
        2 => 300.,
        _ => 220.,
    };
    let options = example.options_panel(cx, FLAGS, CHOICES);

    let files = DiffFile::parse(PATCH).expect("示例 patch 应能解析");
    let state = cx.new(|cx| DiffState::new(files, cx));
    let content = div().h(px(height)).child(
        Diff::new(&state)
            .line_number(line_number)
            .change_background(change_background)
            .h_full(),
    );
    let tip = "DiffFile::parse(patch) 解析补丁；cx.new(|cx| DiffState::new(files, cx)) 持有状态；Diff::new(&state).line_number(true) 渲染，需给定有界高度。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Diff 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            "Diff 以只读、虚拟化的方式审阅补丁，展示新增/删除行、行号与文件头。",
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

crate::component_test_registration!("diff");
