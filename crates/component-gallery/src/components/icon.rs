//! 图标（Icon）示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/icon/
//! 要点：`Icon::new(IconName::X)` 从内置 Lucide 图标集创建图标，
//! `.size(...)` / `.size_8()` 调整尺寸，`.text_color(...)` 设置颜色。
//! 顶部配置项实时切换图标尺寸、颜色与标签。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("icon-colored", "color_heart", true),
    ("icon-labels", "show_labels", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("icon-size", "size", &["24px", "32px", "40px"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let color_heart = example.options.flag("icon-colored", true);
    let show_labels = example.options.flag("icon-labels", true);
    let icon_size_px = [24., 32., 40.][example.options.choice("icon-size", 1)];

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let item = |name: IconName, label: &'static str| {
        let mut column = v_flex()
            .items_center()
            .gap_2()
            .child(Icon::new(name).size(px(icon_size_px)));
        if show_labels {
            column = column.child(div().text_xs().child(label));
        }
        column
    };

    let mut heart = Icon::new(IconName::Heart).size(px(40.));
    if color_heart {
        heart = heart.text_color(cx.theme().danger);
    }

    let content = h_flex()
        .flex_wrap()
        .gap_6()
        .child(item(IconName::Settings, "Settings"))
        .child(item(IconName::Search, "Search"))
        .child(item(IconName::Inbox, "Inbox"))
        .child(item(IconName::Star, "Star"))
        .child(
            v_flex()
                .items_center()
                .gap_2()
                .child(heart)
                .child(div().text_xs().child("自定义尺寸与颜色")),
        );

    let tip = format!(
        "最近操作：{}。图标统一通过 Icon::new(IconName::...) 创建；应用需注册 Assets，否则图标显示为空白。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Icon 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("图标组件渲染内置 Lucide 矢量图标，可像文本一样设置尺寸与颜色。顶部选项实时切换尺寸、颜色与标签。"),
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

crate::component_test!("icon");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "icon",
            &[("icon-colored", true), ("icon-labels", true)],
            &[("icon-size", &["24px", "32px", "40px"], 1)],
            cx,
        )
        .await;
    }
}
