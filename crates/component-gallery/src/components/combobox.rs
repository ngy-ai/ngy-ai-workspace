//! Combobox 组合框示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/combobox/
//! 要点：`ComboboxState::new(SearchableVec::new(items), vec![], window, cx)` 创建状态；
//! `.searchable(true)` 支持搜索，`.multiple(true)` 支持多选，`Combobox::new(&state)` 渲染。
//! 顶部配置项实时切换搜索、多选、清空按钮与控件宽度。

use crate::example::ComponentExample;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    combobox::{Combobox, ComboboxState},
    searchable_list::SearchableVec,
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("combobox-searchable", "searchable", true),
    ("combobox-multiple", "multiple", false),
    ("combobox-cleanable", "cleanable", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("combobox-width", "width", &["280", "320", "400"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let searchable = example.options.flag("combobox-searchable", true);
    let multiple = example.options.flag("combobox-multiple", false);
    let cleanable = example.options.flag("combobox-cleanable", false);
    let width_ix = example.options.choice("combobox-width", 1);
    let width = match width_ix {
        0 => 280.,
        2 => 400.,
        _ => 320.,
    };
    let options = example.options_panel(cx, FLAGS, CHOICES);

    // 真实用法：state 需要在持有 window 的上下文中构造。
    let state = cx.new(|cx| {
        ComboboxState::new(
            SearchableVec::new(vec!["React", "Vue", "Svelte", "Angular"]),
            vec![],
            window,
            cx,
        )
        .searchable(searchable)
        .multiple(multiple)
    });
    let content = v_flex().w(px(width)).gap_3().child(
        Combobox::new(&state)
            .placeholder("选择前端框架...")
            .search_placeholder("搜索...")
            .cleanable(cleanable),
    );
    let tip = "ComboboxState::new(delegate, selected_indices, window, cx) 创建状态；.searchable(true)/.multiple(true) 配置行为；Combobox::new(&state) 渲染。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Combobox 组合框"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("组合框提供可搜索的下拉列表，可单选或多选，适合选项较多的场景。"),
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

crate::component_test!("combobox");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "combobox",
            &[
                ("combobox-searchable", true),
                ("combobox-multiple", false),
                ("combobox-cleanable", false),
            ],
            &[("combobox-width", &["280", "320", "400"], 1)],
            cx,
        )
        .await;
    }
}
