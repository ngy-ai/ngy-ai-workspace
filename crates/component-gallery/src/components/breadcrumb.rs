//! Breadcrumb 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/breadcrumb/
//! 要点：`.child(...)` 逐项添加面包屑，项之间自动插入 Chevron 分隔符；
//! `BreadcrumbItem::new(label).on_click(...)` 让非末项可点击，`.disabled(true)` 禁用单项。
//! 顶部配置项控制导航项是否可点击以及禁用项是否禁用。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    breadcrumb::{Breadcrumb, BreadcrumbItem},
    h_flex, v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("breadcrumb-clickable", "clickable", true),
    ("breadcrumb-disabled", "disabled", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let clickable = example.options.flag("breadcrumb-clickable", true);
    let disabled = example.options.flag("breadcrumb-disabled", true);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let home = BreadcrumbItem::new("首页");
    let home = if clickable {
        home.on_click(|_, _, _| println!("首页"))
    } else {
        home
    };
    let library = BreadcrumbItem::new("组件库");
    let library = if clickable {
        library.on_click(|_, _, _| println!("组件库"))
    } else {
        library
    };
    let restricted = BreadcrumbItem::new("无权限");
    let restricted = if disabled {
        restricted.disabled(true)
    } else {
        restricted
    };

    let content = v_flex()
        .gap_6()
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("基础："),
                )
                .child(
                    Breadcrumb::new()
                        .child(home)
                        .child(library)
                        .child("Breadcrumb"),
                ),
        )
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("禁用项："),
                )
                .child(
                    Breadcrumb::new()
                        .child("首页")
                        .child(restricted)
                        .child("当前页"),
                ),
        );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Breadcrumb 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("面包屑用于展示当前页面在层级结构中的位置，并提供逐级返回上级的导航。顶部选项实时切换导航项的可用状态。"),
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
                .child("Breadcrumb::new() 创建后用 .child(...) 添加 BreadcrumbItem；末项自动高亮，可点击项用 .on_click(...) 响应。"),
        )
}

crate::component_test!("breadcrumb");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "breadcrumb",
            &[
                ("breadcrumb-clickable", true),
                ("breadcrumb-disabled", true),
            ],
            &[],
            cx,
        )
        .await;
    }
}
