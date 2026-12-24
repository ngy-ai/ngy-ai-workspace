//! Radio 单选框示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/radio/
//! 要点：`RadioGroup::vertical(id)` / `horizontal(id)` 组织一组单选；
//! `.selected_index(Some(n))` 由所有者控制选中项，`.on_click(...)` 收到索引 &usize。
//! 顶部配置项实时切换排列方向、禁用状态与受控选中项。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    radio::{Radio, RadioGroup},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("radio-disabled", "disabled", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[
    ("radio-layout", "layout", &["Vertical", "Horizontal"], 0),
    (
        "radio-selection",
        "selection",
        &["跟随标签", "标准配送", "加急配送", "到店自提"],
        0,
    ),
];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let disabled = example.options.flag("radio-disabled", false);
    let layout_index = example.options.choice("radio-layout", 0);
    let selection_index = example.options.choice("radio-selection", 0);
    let selected = match selection_index {
        1 => 0,
        2 => 1,
        3 => 2,
        _ => example.active_tab.min(2),
    };

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let mut group = if layout_index == 1 {
        RadioGroup::horizontal("demo-radio")
    } else {
        RadioGroup::vertical("demo-radio")
    };
    group = group
        .selected_index(Some(selected))
        .child(Radio::new("radio-standard").label("标准配送（3-5 天）"))
        .child(Radio::new("radio-express").label("加急配送（1-2 天）"))
        .child(Radio::new("radio-pickup").label("到店自提"))
        .disabled(disabled)
        .on_click(cx.listener(|this, ix, _, cx| {
            this.last_action = Some(format!("选择了第 {} 项", ix + 1));
            cx.notify();
        }));

    let content = v_flex().w_full().gap_3().child(group).child(
        div()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(format!("当前选中索引：{}", selected)),
    );
    let tip = format!(
        "最近点击：{}。RadioGroup::vertical(id) 组织单选项，.selected_index(Some(n)) 提供受控状态，.on_click(...) 收到 &usize。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Radio 单选框"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("单选框用于从互斥的一组选项中选取唯一一项。"),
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

crate::component_test!("radio");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "radio",
            &[("radio-disabled", false)],
            &[
                ("radio-layout", &["Vertical", "Horizontal"], 0),
                (
                    "radio-selection",
                    &["跟随标签", "标准配送", "加急配送", "到店自提"],
                    0,
                ),
            ],
            cx,
        )
        .await;
    }
}
