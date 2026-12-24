//! Toolbar 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/toolbar/
//! 要点：`Toolbar::new(id)` 创建工具栏，`.child(...)` 添加命令按钮（尺寸自动继承），
//! `.content(...)` 放置分隔符、标签等自定义元素；`ToolbarGroup` 可将控件分组共享标签与尺寸。
//! 顶部配置项切换尺寸、禁用状态与分隔符。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    toolbar::{Toolbar, ToolbarGroup},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("toolbar-disabled", "disabled", false),
    ("toolbar-show-separator", "show_separator", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("toolbar-size", "size", &["XSmall", "Small", "Medium"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let disabled = example.options.flag("toolbar-disabled", false);
    let show_separator = example.options.flag("toolbar-show-separator", true);
    let size = example.options.choice("toolbar-size", 1);

    let separator = || div().mx_1().h(px(16.)).w(px(1.)).bg(cx.theme().border);
    let mut toolbar = Toolbar::new("toolbar-demo")
        .disabled(disabled)
        .child(Button::new("tb-new").ghost().icon(IconName::FilePlus))
        .child(Button::new("tb-open").ghost().icon(IconName::FolderOpen));
    if show_separator {
        toolbar = toolbar.content(separator());
    }
    toolbar = toolbar.child(
        ToolbarGroup::new("tb-group-edit")
            .label("编辑")
            .child(Button::new("tb-cut").ghost().icon(IconName::Scissors))
            .child(Button::new("tb-copy").ghost().icon(IconName::Copy)),
    );
    if show_separator {
        toolbar = toolbar.content(separator());
    }
    toolbar = toolbar.child(Button::new("tb-save").primary().label("保存"));
    let toolbar = match size {
        0 => toolbar.xsmall(),
        1 => toolbar.small(),
        _ => toolbar,
    };

    let content = h_flex()
        .border_1()
        .border_color(cx.theme().border)
        .rounded_lg()
        .child(toolbar);

    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "Toolbar::new(id) 后用 .child(...) 添加 Sizable 控件、.content(...) 加分隔符；ToolbarGroup 可为一组控件共享标签。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Toolbar 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            "工具栏把常用命令集中在一行。顶部选项实时切换尺寸、禁用状态与分隔符。",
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

crate::component_test!("toolbar");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "toolbar",
            &[
                ("toolbar-disabled", false),
                ("toolbar-show-separator", true),
            ],
            &[("toolbar-size", &["XSmall", "Small", "Medium"], 1)],
            cx,
        )
        .await;
    }
}
