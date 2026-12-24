//! GroupBox 分组框示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/group-box/
//! 要点：`GroupBox::new()` 创建分组，`.title()/.footer()` 设置标题与脚注，
//! `GroupBoxVariants` 提供 `.normal()/.fill()/.outline()` 三种表面样式。
//! 顶部配置项实时切换标题、脚注与第三个分组的表面样式。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    group_box::{GroupBox, GroupBoxVariant, GroupBoxVariants},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("group-box-titles", "titles", true),
    ("group-box-footer", "footer", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "group-box-variant",
    "variant",
    &["Normal", "Fill", "Outline"],
    2,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_titles = example.options.flag("group-box-titles", true);
    let show_footer = example.options.flag("group-box-footer", false);
    let variant_index = example.options.choice("group-box-variant", 2);
    let third_variant = GroupBoxVariant::from_str(["normal", "fill", "outline"][variant_index]);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let mut first = GroupBox::new();
    if show_titles {
        first = first.title("普通分组");
    }
    if show_footer {
        first = first.footer("这是普通分组的脚注。");
    }
    first = first.child("没有背景与边框的轻量分组，仅通过间距与标题划分内容。");

    let mut second = GroupBox::new().fill();
    if show_titles {
        second = second.title("填充分组");
    }
    if show_footer {
        second = second.footer("这是填充分组的脚注。");
    }
    second = second.child("使用主题分组色的填充表面，适合突出一组相关内容。");

    let mut third = GroupBox::new().with_variant(third_variant);
    if show_titles {
        third = third.title("描边分组");
    }
    third = third
        .footer("脚注渲染在表面之外，可用于补充说明。")
        .child("带边框的分组表面，标题与内容上下排列。");

    let content = v_flex()
        .w_full()
        .gap_5()
        .child(first)
        .child(second)
        .child(third);

    let tip = "GroupBox::new() 创建分组；.title(...) 设置标题；.footer(...) 添加脚注；.normal()/.fill()/.outline() 切换表面样式。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("GroupBox 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("GroupBox 将相关内容组织在一个带可选标题与脚注的容器中。顶部选项实时切换标题、脚注与表面样式。"),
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

crate::component_test!("group-box");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "group-box",
            &[("group-box-titles", true), ("group-box-footer", false)],
            &[("group-box-variant", &["Normal", "Fill", "Outline"], 2)],
            cx,
        )
        .await;
    }
}
