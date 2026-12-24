//! Sidebar 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/sidebar/
//! 要点：`Sidebar::new(id)` 创建侧边栏，`.header(...)/.footer(...)` 设置首尾区域，
//! `.child(...)` 添加实现了 `SidebarItem` 的分组；`SidebarGroup` + `SidebarMenuItem` 组合导航项，
//! `.collapsible(...)/.collapsed(...)` 控制折叠行为。
//! 顶部配置项切换折叠模式与初始折叠状态。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, h_flex,
    sidebar::{
        Sidebar, SidebarCollapsible, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenuItem,
    },
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("sidebar-collapsed", "collapsed", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "sidebar-collapsible",
    "collapsible",
    &["Icon", "Offcanvas", "None"],
    0,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let collapsed = example.options.flag("sidebar-collapsed", false);
    let collapsible_index = example.options.choice("sidebar-collapsible", 0);
    let collapsible = match collapsible_index {
        1 => SidebarCollapsible::Offcanvas,
        2 => SidebarCollapsible::None,
        _ => SidebarCollapsible::Icon,
    };

    // 侧边栏通常放在窗口一侧；这里以固定宽度的容器展示其结构。
    let content = v_flex().w(px(240.)).gap_2().child(
        Sidebar::new("sidebar-demo")
            .collapsible(collapsible)
            .collapsed(collapsed)
            .header(
                SidebarHeader::new().child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(IconName::Boxes))
                        .child("我的应用"),
                ),
            )
            .child(
                SidebarGroup::new("导航")
                    .child(SidebarMenuItem::new("首页").icon(Icon::new(IconName::House)))
                    .child(SidebarMenuItem::new("文档").icon(Icon::new(IconName::FileText)))
                    .child(SidebarMenuItem::new("设置").icon(Icon::new(IconName::Settings))),
            )
            .footer(SidebarFooter::new().child(div().text_sm().child("版本 1.0"))),
    );
    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "Sidebar::new 后用 .child 添加 SidebarGroup；.collapsible(SidebarCollapsible::Icon) 让折叠后仅显示图标。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Sidebar 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("侧边栏承载应用级导航，按分组组织菜单项，并可在展开与仅图标模式之间折叠。"),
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

crate::component_test!("sidebar");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "sidebar",
            &[("sidebar-collapsed", false)],
            &[("sidebar-collapsible", &["Icon", "Offcanvas", "None"], 0)],
            cx,
        )
        .await;
    }
}
