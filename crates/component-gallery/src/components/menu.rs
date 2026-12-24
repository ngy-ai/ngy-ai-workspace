//! Menu 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/menu/
//! 要点：`PopupMenu::build(window, cx, ...)` 构建菜单实体，`.item(...)` 添加菜单项；
//! `PopupMenuItem::new(label)` 支持 `.icon(...)/.checked(...)/.danger()/.on_click(...)`，
//! 常用 `Button::dropdown_menu(...)` 作为触发器。
//! 顶部配置项实时切换勾选态、禁用态与危险项高亮。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    button::Button,
    h_flex,
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("menu-checked", "checked", true),
    ("menu-disabled", "disabled", true),
    ("menu-danger", "danger", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let checked = example.options.flag("menu-checked", true);
    let disabled = example.options.flag("menu-disabled", true);
    let danger = example.options.flag("menu-danger", true);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    // 用 Button 的 dropdown_menu 作为触发器，点击后弹出 PopupMenu。
    let content = h_flex().gap_3().child(
        Button::new("menu-trigger")
            .outline()
            .label("打开文件菜单")
            .icon(IconName::Folder)
            .dropdown_menu(move |menu: PopupMenu, _, _| {
                let mut menu = menu.item(
                    PopupMenuItem::new("新建")
                        .icon(IconName::Plus)
                        .on_click(|_, _, _| println!("新建")),
                );
                menu = menu.item(
                    PopupMenuItem::new("自动保存")
                        .icon(IconName::Check)
                        .checked(checked),
                );
                menu = menu.item(PopupMenuItem::separator());
                menu = menu.item(PopupMenuItem::new("只读模式").disabled(disabled));
                let mut delete = PopupMenuItem::new("删除")
                    .icon(IconName::Trash)
                    .on_click(|_, _, _| println!("删除"));
                if danger {
                    delete = delete.danger();
                }
                menu.item(delete)
            }),
    );

    let tip = format!(
        "最近操作：{}。菜单项用 PopupMenuItem::new 构建，.separator() 插入分隔线，.danger() 标记危险操作。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Menu 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("菜单在有限的浮层空间内组织一组命令，支持图标、勾选态、禁用态与危险操作高亮。顶部选项实时切换勾选、禁用与危险项。"),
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

crate::component_test!("menu");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "menu",
            &[
                ("menu-checked", true),
                ("menu-disabled", true),
                ("menu-danger", true),
            ],
            &[],
            cx,
        )
        .await;
    }
}
