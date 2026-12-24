//! Tree 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/tree/
//! 要点：`TreeState::new(cx).items(...)` 构造层级数据；`TreeItem::new(id, label)` 支持
//! `.expanded(true)` 与 `.child(...)`；`tree(&state, render)` 负责渲染每一行。
//! 顶部配置项切换初始展开状态与容器高度。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, h_flex, list::ListItem, tree::TreeItem, tree::TreeState, tree::tree, v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("tree-expanded", "expanded", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("tree-height", "height", &["160", "220", "320"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let expanded = example.options.flag("tree-expanded", true);
    let height = [160., 220., 320.][example.options.choice("tree-height", 1)];

    let state = cx.new(|cx| {
        TreeState::new(cx).items(vec![
            TreeItem::new("src", "src")
                .expanded(expanded)
                .child(TreeItem::new("src/main.rs", "main.rs"))
                .child(TreeItem::new("src/lib.rs", "lib.rs")),
            TreeItem::new("Cargo.toml", "Cargo.toml"),
            TreeItem::new("README.md", "README.md"),
        ])
    });

    let content = div()
        .h(px(height))
        .child(tree(&state, |ix, entry, _, _, _| {
            ListItem::new(ix).child(h_flex().gap_2().child(entry.item().label.clone()))
        }));

    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "TreeState::new(cx).items(vec![TreeItem::new(id, label)]) 构造数据；TreeItem 用 .expanded/.child 描述层级；tree(&state, |ix, entry, ...| ListItem) 渲染行。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Tree 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            "Tree 以缩进层级展示树形数据。顶部选项实时切换初始展开状态与容器高度。",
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

crate::component_test!("tree");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "tree",
            &[("tree-expanded", true)],
            &[("tree-height", &["160", "220", "320"], 1)],
            cx,
        )
        .await;
    }
}
