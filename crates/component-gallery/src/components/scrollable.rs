//! Scrollable 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/scrollable/
//! 要点：`.overflow_y_scrollbar()` 加纵向滚动条，
//! `.overflow_x_scrollbar()` / `.overflow_scrollbar()` 对应横向与双向滚动。
//! 顶部配置项切换滚动条方向与边界回弹。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("scrollable-bounce", "scroll_bounce", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "scrollable-axis",
    "axis",
    &["Vertical", "Horizontal", "Both"],
    0,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let axis = example.options.choice("scrollable-axis", 0);
    let bounce = example.options.flag("scrollable-bounce", false);
    let muted = cx.theme().muted;

    let base = div()
        .id("demo-scrollable-y")
        .h(px(180.))
        .w_full()
        .p_3()
        .gap_2()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border);
    let scroll_area = match axis {
        1 => base.overflow_x_scrollbar().scroll_bounce(bounce),
        2 => base.overflow_scrollbar().scroll_bounce(bounce),
        _ => base.overflow_y_scrollbar().scroll_bounce(bounce),
    };

    let content = v_flex()
        .gap_4()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("纵向滚动：容器高度固定，超出部分通过右侧滚动条浏览。"),
        )
        .child(scroll_area.children((0..24).map(|i| {
            div()
                .h(px(32.))
                .w_full()
                .px_3()
                .flex()
                .items_center()
                .rounded_md()
                .bg(muted)
                .child(format!("可滚动列表项 {}", i + 1))
        })))
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("横向滚动：内容宽度超出容器时显示底部滚动条。"),
        )
        .child(
            div()
                .id("demo-scrollable-x")
                .w_full()
                .p_3()
                .overflow_x_scrollbar()
                .child(h_flex().gap_2().children((0..20).map(|i| {
                    div()
                        .w(px(140.))
                        .h(px(64.))
                        .flex_none()
                        .rounded_md()
                        .bg(muted)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(format!("卡片 {}", i + 1))
                }))),
        );
    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip =
        "调用 `.id(...)` 可让多个滚动区域拥有独立的滚动位置；`.scroll_bounce(true)` 开启回弹。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Scrollable 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Scrollable 在普通滚动容器之上叠加样式化滚动条，保留原容器作为滚动区域。"),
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

crate::component_test!("scrollable");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "scrollable",
            &[("scrollable-bounce", false)],
            &[("scrollable-axis", &["Vertical", "Horizontal", "Both"], 0)],
            cx,
        )
        .await;
    }
}
