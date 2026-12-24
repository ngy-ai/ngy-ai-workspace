//! Settings 设置页面示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/settings/
//! 要点：`Settings::new(id)` 创建设置界面，组合 `SettingPage` / `SettingGroup` /
//! `SettingItem` / `SettingField` 描述分组与控件，字段用闭包读写应用状态。
//! 顶部配置项切换搜索与页面重置能力。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::setting::{
    SettingField, SettingGroup, SettingItem, SettingPage, Settings,
};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("settings-searchable", "searchable", false),
    ("settings-resettable", "resettable", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let searchable = example.options.flag("settings-searchable", false);
    let resettable = example.options.flag("settings-resettable", true);
    let content = Settings::new("demo-settings")
        .searchable(searchable)
        .pages(vec![
            SettingPage::new("常规")
                .default_open(true)
                .resettable(resettable)
                .group(SettingGroup::new().title("外观与行为").items(vec![
                    SettingItem::new(
                        "深色模式",
                        SettingField::switch(|_| false, |value, _| {
                            println!("深色模式: {value}");
                        }),
                    )
                    .description("切换应用的明暗外观。"),
                    SettingItem::new(
                        "自动保存",
                        SettingField::checkbox(|_| true, |value, _| {
                            println!("自动保存: {value}");
                        }),
                    )
                    .description("编辑后自动保存草稿。"),
                ])),
            SettingPage::new("关于").group(SettingGroup::new().item(SettingItem::new(
                "版本",
                SettingField::render(|_, _, _| "1.0.0"),
            ))),
        ]);
    let tip = "Settings::new(id).pages(...) 添加页面；SettingGroup::title(...) 分组；SettingItem::new(title, field) 添加设置项；SettingField::switch/input/dropdown 提供控件。";
    let options = example.options_panel(cx, FLAGS, CHOICES);

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Settings 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            "Settings 以侧栏页面 + 分组 + 设置项组织应用偏好，内置搜索与重置能力。",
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

crate::component_test!("settings");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "settings",
            &[
                ("settings-searchable", false),
                ("settings-resettable", true),
            ],
            &[],
            cx,
        )
        .await;
    }
}
