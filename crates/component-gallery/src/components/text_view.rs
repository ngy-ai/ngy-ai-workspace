//! Text View 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/text-view/
//! 要点：`markdown(...)` 渲染 Markdown，`TextView::html(...)` 渲染 HTML，
//! `.on_link_click(...)` 处理链接，`.max_lines(...)` 限制显示行数。
//! 顶部配置项切换 Markdown 最大行数与内部滚动。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::text::{TextView, markdown};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;

const MARKDOWN: &str = r#"# 示例文档

这是一段 **Markdown** 文本，支持 *强调* 与 `行内代码`。

- 列表项一
- 列表项二

> 引用块：TextView 会继承容器的文字颜色与样式。

[访问 GPUI Kit](https://gpui-kit.com)
"#;

static FLAGS: &[(&str, &str, bool)] = &[("text-view-scrollable", "scrollable", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("text-view-max-lines", "max_lines", &["3", "10", "20"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let scrollable = example.options.flag("text-view-scrollable", false);
    let max_lines = [3usize, 10, 20][example.options.choice("text-view-max-lines", 1)];

    let muted = cx.theme().muted_foreground;
    let content = v_flex()
        .gap_4()
        .child(
            div()
                .text_sm()
                .text_color(muted)
                .child("Markdown：标题、列表、引用、代码块与链接。"),
        )
        .child(
            markdown(MARKDOWN)
                .max_lines(max_lines)
                .scrollable(scrollable),
        )
        .child(
            div()
                .text_sm()
                .text_color(muted)
                .child("HTML：使用 TextView::html(id, source) 渲染。"),
        )
        .child(TextView::html(
            "demo-html",
            "<p>这是 <b>HTML</b> 文本。</p>",
        ));

    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "`.scrollable(true)` 允许内部滚动；链接点击默认交给应用打开 URL，可用 `.on_link_click(...)` 接管。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Text View 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Text View 负责富文本渲染与交互，内置 Markdown 与 HTML 支持。顶部选项实时切换最大行数与滚动。"),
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

crate::component_test!("text-view");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "text-view",
            &[("text-view-scrollable", false)],
            &[("text-view-max-lines", &["3", "10", "20"], 1)],
            cx,
        )
        .await;
    }
}
