//! InputGroup 输入组示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/input-group/
//! 要点：`InputGroup::new(id)` 创建统一边框，`.input(...)` 放入输入框，
//! `.addon(...)` 添加图标/文本/按钮，`.align(...)` 控制 addon 的停靠侧。
//! 顶部配置项实时切换字数提示、禁用态与操作区停靠侧。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon,
    input::{
        InputGroup, InputGroupAddon, InputGroupAddonAlignment, InputGroupButton, InputGroupInput,
        InputGroupText,
    },
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("input-group-counter", "show_count", true),
    ("input-group-disabled", "disabled", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "input-group-align",
    "align",
    &["InlineStart", "InlineEnd", "BlockStart", "BlockEnd"],
    1,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_count = example.options.flag("input-group-counter", true);
    let disabled = example.options.flag("input-group-disabled", false);
    let align = match example.options.choice("input-group-align", 1) {
        0 => InputGroupAddonAlignment::InlineStart,
        1 => InputGroupAddonAlignment::InlineEnd,
        2 => InputGroupAddonAlignment::BlockStart,
        _ => InputGroupAddonAlignment::BlockEnd,
    };

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let value = example.input.read(cx).value().to_string();
    let count = value.chars().count();

    let mut action_addon = InputGroupAddon::new("search-action").align(align);
    if show_count {
        action_addon = action_addon.child(InputGroupText::new().child(format!("{count} 字")));
    }
    action_addon = action_addon.child(
        InputGroupButton::new("clear")
            .label("清空")
            .disabled(count == 0)
            .on_click(cx.listener(|this: &mut ComponentExample, _, window, cx| {
                this.input.update(cx, |state, cx| {
                    state.set_value("", window, cx);
                });
            })),
    );

    let content = v_flex()
        .w_full()
        .gap_4()
        .child(
            InputGroup::new("demo-search-group")
                .disabled(disabled)
                .input(InputGroupInput::new(&example.input).aria_label("搜索"))
                .addon(
                    InputGroupAddon::new("search-icon").child(Icon::new(IconName::Search).size_4()),
                )
                .addon(action_addon),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!("当前输入：{value}")),
        );

    let tip = "InputGroup::new(id) 创建组；.input(...) 放入 InputGroupInput；.addon(...) 添加内容；.align(InlineEnd) 放到右侧。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("InputGroup 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("InputGroup 将输入框与图标、文本、按钮组合在同一个边框内，对齐方式灵活。顶部选项实时切换字数提示、禁用态与对齐。"),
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

crate::component_test!("input-group");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "input-group",
            &[
                ("input-group-counter", true),
                ("input-group-disabled", false),
            ],
            &[(
                "input-group-align",
                &["InlineStart", "InlineEnd", "BlockStart", "BlockEnd"],
                1,
            )],
            cx,
        )
        .await;
    }
}
