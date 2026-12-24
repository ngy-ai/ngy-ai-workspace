//! Accordion 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/accordion/
//! 要点：`.item(...)` 添加分区，`.multiple(...)` 允许多项展开，
//! `.bordered(...)` 控制边框，`Sizable::with_size(...)` 控制尺寸，
//! `.disabled(...)` 禁用交互，`.on_toggle_click(...)` 监听展开项变化。
//! 顶部配置项实时切换这些参数，并显示最近事件。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, Size, StyledExt as _, accordion::Accordion,
    checkbox::Checkbox, h_flex, select::Select, v_flex,
};
use gpui_kit::*;

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let is_open = |index: usize| example.accordion_open.contains(&index);
    let is_nested_open = |index: usize| example.nested_accordion_open.contains(&index);
    let size = example
        .accordion_size
        .read(cx)
        .selected_value()
        .map(|value| Size::from_str(value))
        .unwrap_or_default();
    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Accordion 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("参考 gpui-kit.com 官方示例：基础折叠、多项展开、自定义标题与嵌套面板。"),
                ),
        )
        .child(
            div()
                .w_full()
                .p_4()
                .rounded_xl()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().group_box)
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .items_center()
                        .gap_4()
                        .child(
                            Checkbox::new("accordion-multiple")
                                .label("multiple")
                                .checked(example.accordion_multiple)
                                .on_change(cx.listener(|this, checked, _, cx| {
                                    this.accordion_multiple = *checked;
                                    this.last_action = Some(format!(
                                        "multiple：{}",
                                        if *checked { "开启" } else { "关闭" }
                                    ));
                                    cx.notify();
                                })),
                        )
                        .child(
                            Checkbox::new("accordion-bordered")
                                .label("bordered")
                                .checked(example.accordion_bordered)
                                .on_change(cx.listener(|this, checked, _, cx| {
                                    this.accordion_bordered = *checked;
                                    this.last_action = Some(format!(
                                        "bordered：{}",
                                        if *checked { "开启" } else { "关闭" }
                                    ));
                                    cx.notify();
                                })),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(div().text_sm().child("尺寸"))
                                .child(
                                    Select::new(&example.accordion_size)
                                        .id("accordion-size-select")
                                        .accessibility_label("尺寸")
                                        .w(px(112.)),
                                ),
                        )
                        .child(
                            Checkbox::new("accordion-disabled")
                                .label("禁用")
                                .checked(example.accordion_disabled)
                                .on_change(cx.listener(|this, checked, _, cx| {
                                    this.accordion_disabled = *checked;
                                    this.last_action = Some(format!(
                                        "禁用：{}",
                                        if *checked { "开启" } else { "关闭" }
                                    ));
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .ml_auto()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!(
                                    "事件：{}",
                                    example.last_action.as_deref().unwrap_or("无")
                                )),
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .p_6()
                .rounded_xl()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(
                    Accordion::new("example-accordion")
                        .multiple(example.accordion_multiple)
                        .bordered(example.accordion_bordered)
                        .disabled(example.accordion_disabled)
                        .with_size(size)
                        .item(|item| {
                            item.title("基础折叠面板")
                                .open(is_open(0))
                                .child("这是一段可折叠的内容。点击标题可以展开或收起该分区。")
                        })
                        .item(|item| {
                            item.title("支持同时展开多个面板")
                                .open(is_open(1))
                                .child(format!(
                                    "当前 multiple={}，{}。",
                                    example.accordion_multiple,
                                    if example.accordion_multiple {
                                        "多个分区可以同时保持展开"
                                    } else {
                                        "每次只能展开一个分区"
                                    }
                                ))
                        })
                        .item(|item| {
                            item.title(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(Icon::new(IconName::Settings))
                                    .child("自定义图标标题"),
                            )
                            .open(is_open(2))
                            .child("标题可以是任意元素，这里组合了 Settings 图标和文字。")
                        })
                        .item(|item| {
                            item.title("嵌套 Accordion")
                                .open(is_open(3))
                                .child(
                                    Accordion::new("example-nested-accordion")
                                        .multiple(example.accordion_multiple)
                                        .bordered(example.accordion_bordered)
                                        .disabled(example.accordion_disabled)
                                        .with_size(size)
                                        .item(|item| {
                                            item.title("子面板 1")
                                                .open(is_nested_open(0))
                                                .child("嵌套面板中的第一段内容。")
                                        })
                                        .item(|item| {
                                            item.title("子面板 2")
                                                .open(is_nested_open(1))
                                                .child("嵌套面板中的第二段内容。")
                                        })
                                        .on_toggle_click(cx.listener(
                                            |this, open_indices: &[usize], _, cx| {
                                                this.nested_accordion_open = open_indices.to_vec();
                                                this.last_action = Some(format!(
                                                    "嵌套展开项：{:?}",
                                                    open_indices
                                                ));
                                                cx.notify();
                                            },
                                        )),
                                )
                        })
                        .on_toggle_click(cx.listener(|this, open_indices: &[usize], _, cx| {
                            this.accordion_open = open_indices.to_vec();
                            this.last_action = Some(format!("展开项：{:?}", open_indices));
                            cx.notify();
                        })),
                ),
        )
}

crate::component_test!("accordion");

#[cfg(test)]
mod toggle_tests {
    #[gpui_kit::test]
    async fn clicking_item_expands_it(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_accordion_toggle(cx).await;
    }

    #[gpui_kit::test]
    async fn clicking_nested_item_expands_it(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_nested_accordion_toggle(cx).await;
    }

    #[gpui_kit::test]
    async fn config_controls_change_accordion(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_accordion_config(cx).await;
    }
}
