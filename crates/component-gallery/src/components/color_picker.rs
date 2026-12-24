//! ColorPicker 颜色选择器示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/color-picker/
//! 要点：`ColorPickerState::new(window, cx)` 持有状态，`ColorPicker::new(&state)` 渲染；
//! 支持预设色板、HSLA 滑杆与 Hex 输入，`ColorSelect` 适合放在表单字段中。
//! 顶部配置项控制标签与图标是否显示。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, color_picker::ColorPicker, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("color-picker-label", "label", true),
    ("color-picker-icon", "icon", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_label = example.options.flag("color-picker-label", true);
    let show_icon = example.options.flag("color-picker-icon", false);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let state = example
        .color_picker_state
        .as_ref()
        .expect("color picker state");
    let mut picker = ColorPicker::new(state);
    if show_label {
        picker = picker.label("主题色");
    }
    if show_icon {
        picker = picker.icon(IconName::Palette);
    }
    let content = v_flex().w_full().gap_4().child(picker);
    #[cfg(test)]
    let content = content.id("example-color-picker").test_support();

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("ColorPicker 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("颜色选择器提供预设色板、HSLA 滑杆与 Hex 输入框，可设置默认颜色与常用色。顶部选项实时切换标签与图标。"),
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
                .child("ColorPickerState::new(window, cx) 创建状态；ColorPicker::new(&state) 渲染；.label(...) 添加标签；ColorSelect 用于表单。"),
        )
}

crate::component_test!("color-picker");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "color-picker",
            &[("color-picker-label", true), ("color-picker-icon", false)],
            &[],
            cx,
        )
        .await;
    }

    #[gpui_kit::test]
    async fn click_opens_picker(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_color_picker_click(cx).await;
    }
}
