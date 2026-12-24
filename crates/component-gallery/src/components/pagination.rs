//! Pagination 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/pagination/
//! 要点：`.current_page(n)` 设置当前页，`.total_pages(n)` 设置总页数，
//! `.on_click(...)` 处理翻页，`.compact()` 切换紧凑样式。
//! 顶部配置项实时切换常规分页的紧凑模式、禁用状态与语义尺寸。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::pagination::Pagination;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("pagination-compact", "compact", false),
    ("pagination-disabled", "disabled", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("pagination-size", "size", &["Small", "Medium", "Large"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let compact = example.options.flag("pagination-compact", false);
    let disabled = example.options.flag("pagination-disabled", false);
    let size_index = example.options.choice("pagination-size", 1);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let muted = cx.theme().muted_foreground;
    let mut first = Pagination::new("demo-pagination")
        .current_page(3)
        .total_pages(10)
        .on_click(|page, _, _| println!("跳转到第 {} 页", page));
    if compact {
        first = first.compact();
    }
    if disabled {
        first = first.disabled(true);
    }
    first = match size_index {
        0 => first.small(),
        2 => first.large(),
        _ => first,
    };

    let content = v_flex()
        .gap_5()
        .child(
            div()
                .text_sm()
                .text_color(muted)
                .child("常规分页：共 10 页，当前第 3 页，最多显示 5 个页码按钮。"),
        )
        .child(first)
        .child(
            div()
                .text_sm()
                .text_color(muted)
                .child("大数据集：`.visible_pages(10)` 显示更多页码，`.large()` 调整尺寸。"),
        )
        .child(
            Pagination::new("demo-pagination-many")
                .current_page(25)
                .total_pages(100)
                .visible_pages(10)
                .large()
                .on_click(|page, _, _| println!("加载第 {} 页数据", page)),
        )
        .child(
            div()
                .text_sm()
                .text_color(muted)
                .child("紧凑模式：只保留上一页/下一页按钮，这里同时演示禁用状态。"),
        )
        .child(
            Pagination::new("demo-pagination-compact")
                .compact()
                .current_page(3)
                .total_pages(10)
                .small()
                .disabled(true),
        );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Pagination 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            "分页器用于在多页内容之间导航，支持页码按钮、紧凑模式与自定义尺寸。",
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
                .child("点击页码或上一页/下一页会在终端打印目标页码；页码从 1 开始。"),
        )
}

crate::component_test!("pagination");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "pagination",
            &[
                ("pagination-compact", false),
                ("pagination-disabled", false),
            ],
            &[("pagination-size", &["Small", "Medium", "Large"], 1)],
            cx,
        )
        .await;
    }
}
