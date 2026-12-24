//! DropdownButton 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/dropdown-button/
//! 要点：`DropdownButton::new(id)` 创建拆分按钮，`.button(...)` 设置左侧主操作，
//! `.dropdown_menu(...)` 绑定右侧菜单，`.menu_accessibility_label(...)` 设置菜单的无障碍名称。
//! 顶部配置项实时切换主按钮外观变体与图标。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    button::{Button, ButtonVariants as _, DropdownButton},
    h_flex,
    menu::{PopupMenu, PopupMenuItem},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("dropdown-button-icon", "icon", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "dropdown-button-variant",
    "variant",
    &["primary", "outline", "ghost", "danger"],
    0,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_icon = example.options.flag("dropdown-button-icon", true);
    let variant_ix = example.options.choice("dropdown-button-variant", 0);
    let mut button = match variant_ix {
        1 => Button::new("save-doc").outline(),
        2 => Button::new("save-doc").ghost(),
        3 => Button::new("save-doc").danger(),
        _ => Button::new("save-doc").primary(),
    }
    .label("保存");
    if show_icon {
        button = button.icon(IconName::Save);
    }
    let options = example.options_panel(cx, FLAGS, CHOICES);

    let content = h_flex().gap_4().child(
        DropdownButton::new("dropdown-button-demo")
            .button(button)
            .menu_accessibility_label("更多保存选项")
            .dropdown_menu(|menu: PopupMenu, _, _| {
                menu.item(
                    PopupMenuItem::new("另存为...")
                        .icon(IconName::Copy)
                        .on_click(|_, _, _| println!("另存为")),
                )
                .item(PopupMenuItem::separator())
                .item(
                    PopupMenuItem::new("导出为 PDF")
                        .icon(IconName::FileDown)
                        .on_click(|_, _, _| println!("导出 PDF")),
                )
            }),
    );

    let tip = format!(
        "最近操作：{}。拆分按钮把高频主操作与扩展命令分开，左侧点击执行保存，右侧箭头展开菜单。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("DropdownButton 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("拆分按钮提供一个主操作按钮与一个下拉菜单，适用于“保存 / 另存为”这类带附属选项的场景。"),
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

crate::component_test!("dropdown-button");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "dropdown-button",
            &[("dropdown-button-icon", true)],
            &[(
                "dropdown-button-variant",
                &["primary", "outline", "ghost", "danger"],
                0,
            )],
            cx,
        )
        .await;
    }
}
