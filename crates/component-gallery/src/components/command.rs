//! 命令面板（Command）示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/command/
//! 要点：`CommandState` 保存查询与选中状态，`Command::new(&state)` 构建面板，
//! `.group(...)` 添加分组，`CommandItem::new().label(...).icon(...)` 添加命令项。
//! 顶部配置项实时切换边框与占位提示。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, StyledExt as _,
    command::{Command, CommandGroup, CommandItem, CommandState},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("command-bordered", "bordered", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "command-placeholder",
    "placeholder",
    &["输入命令或搜索…", "搜索命令…", "键入以过滤…"],
    0,
)];

pub(crate) fn render(
    example: &ComponentExample,
    window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let bordered = example.options.flag("command-bordered", false);
    let placeholder_ix = example.options.choice("command-placeholder", 0);
    let placeholder = ["输入命令或搜索…", "搜索命令…", "键入以过滤…"][placeholder_ix];
    let options = example.options_panel(cx, FLAGS, CHOICES);

    // 真实应用中 CommandState 由视图持有，在拥有 Window 的 new() 中创建一次并复用。
    let state = cx.new(|cx| CommandState::new(window, cx));

    let content = Command::new(&state)
        .bordered(bordered)
        .placeholder(placeholder)
        .group(
            CommandGroup::new()
                .label("建议")
                .item(CommandItem::new().label("日历").icon(IconName::Calendar))
                .item(CommandItem::new().label("搜索表情").icon(IconName::Search))
                .item(
                    CommandItem::new()
                        .label("计算器")
                        .icon(IconName::Calculator),
                ),
        )
        .separator()
        .group(
            CommandGroup::new()
                .label("设置")
                .item(CommandItem::new().label("个人资料").icon(IconName::User))
                .item(CommandItem::new().label("账单").icon(IconName::Settings)),
        )
        .empty(|_, _, _| {
            v_flex()
                .items_center()
                .gap_2()
                .child(Icon::new(IconName::Search).size_8())
                .child("没有匹配的命令。")
        })
        .on_confirm(|index: gpui_kit::base::IndexPath, _, _| {
            let _ = example;
            let _ = index;
        });

    let tip = format!(
        "最近操作：{}。Command 把命令按 group 分组，item 可带图标与快捷键提示，输入关键字即时过滤。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Command 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("命令面板提供一个可搜索的命令列表，支持分组、图标、键盘导航与确认回调。"),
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

crate::component_test!("command");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "command",
            &[("command-bordered", false)],
            &[(
                "command-placeholder",
                &["输入命令或搜索…", "搜索命令…", "键入以过滤…"],
                0,
            )],
            cx,
        )
        .await;
    }
}
