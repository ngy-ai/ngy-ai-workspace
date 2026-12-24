//! Collapsible 折叠面板示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/collapsible/
//! 要点：`Collapsible::new()` 创建容器，`.open(bool)` 控制展开，
//! `.content(...)` 放入可折叠内容，普通子节点作为始终可见的触发器。
//! 顶部配置项控制初始展开状态与触发按钮是否显示。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, button::Button, collapsible::Collapsible, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("collapsible-open", "open", false),
    ("collapsible-show-button", "show_button", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let open = example.options.flag("collapsible-open", false);
    let show_button = example.options.flag("collapsible-show-button", true);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let mut content = v_flex().gap_3();
    if show_button {
        content = content.child(
            Button::new("collapsible-toggle")
                .outline()
                .label(if example.switch {
                    "收起详情"
                } else {
                    "展开详情"
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.switch = !this.switch;
                    cx.notify();
                })),
        );
    }
    content = content.child(
        Collapsible::new().open(example.switch || open).content(
            div()
                .p_4()
                .rounded_lg()
                .bg(cx.theme().muted.opacity(0.3))
                .child("这里是折叠起来的详细内容，点击上方按钮即可展开或收起。"),
        ),
    );
    let tip = format!(
        "当前状态：{}。Collapsible::new() 创建容器；.open(bool) 控制展开；.content(...) 放入折叠内容。",
        if example.switch {
            "已展开"
        } else {
            "已收起"
        }
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Collapsible 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Collapsible 在单一容器内切换内容的可见性，适合展示可按需展开的补充说明。顶部选项实时切换展开状态。"),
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

crate::component_test!("collapsible");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "collapsible",
            &[
                ("collapsible-open", false),
                ("collapsible-show-button", true),
            ],
            &[],
            cx,
        )
        .await;
    }
}
