//! Virtual List 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/virtual-list/
//! 要点：`v_virtual_list(entity, id, sizes, render)` 只渲染可视区域内的行；
//! `sizes` 用 `Rc<Vec<Size<Pixels>>>` 描述每一行的固定尺寸。
//! 顶部配置项切换数据总量与行高。

use std::rc::Rc;

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, v_flex, v_virtual_list};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[
    ("virtual-list-count", "count", &["100", "1000", "5000"], 1),
    (
        "virtual-list-row-height",
        "row_height",
        &["24", "30", "40"],
        1,
    ),
];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let count = [100usize, 1000, 5000][example.options.choice("virtual-list-count", 1)];
    let row_height = [24., 30., 40.][example.options.choice("virtual-list-row-height", 1)];

    // 数据只有可视行会被真正构建，尺寸表用 Rc 共享。
    let sizes = Rc::new(
        (0..count)
            .map(|_| size(px(320.), px(row_height)))
            .collect::<Vec<_>>(),
    );
    let content = div().h(px(240.)).child(v_virtual_list(
        cx.entity().clone(),
        "example-virtual-list",
        sizes,
        move |_, visible_range, _, _| {
            visible_range
                .map(|ix| {
                    div()
                        .h(px(row_height))
                        .w_full()
                        .px_3()
                        .flex()
                        .items_center()
                        .child(format!("第 {} 行（共 {} 行）", ix + 1, count))
                })
                .collect()
        },
    ));

    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "v_virtual_list(cx.entity(), id, Rc<Vec<Size>>, |_, visible_range, _, _| ...) 创建纵向虚拟列表；visible_range 只包含当前可见行。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Virtual List 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            "Virtual List 通过虚拟化只绘制可见行。顶部选项实时切换数据总量与行高。",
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

crate::component_test!("virtual-list");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "virtual-list",
            &[],
            &[
                ("virtual-list-count", &["100", "1000", "5000"], 1),
                ("virtual-list-row-height", &["24", "30", "40"], 1),
            ],
            cx,
        )
        .await;
    }
}
