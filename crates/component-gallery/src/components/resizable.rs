//! Resizable 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/resizable/
//! 要点：`h_resizable` / `v_resizable` 建立面板组，
//! `resizable_panel().size(...)` 设置初始尺寸，`.size_range(...)` 限制拖动范围。
//! 顶部配置项实时切换尺寸范围限制与初始面板尺寸。

use crate::example::ComponentExample;
use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("resizable-limit", "size_range", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "resizable-panel-size",
    "panel_size",
    &["120", "180", "240"],
    1,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let limit = example.options.flag("resizable-limit", true);
    let size_index = example.options.choice("resizable-panel-size", 1);
    let panel_size = [120f32, 180., 240.][size_index];

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let muted = cx.theme().muted;
    let accent = cx.theme().primary.opacity(0.15);
    let panel = |label: &'static str, color| {
        div()
            .size_full()
            .p_4()
            .rounded_lg()
            .bg(color)
            .child(div().font_semibold().child(label))
            .into_any_element()
    };

    let mut left = resizable_panel().size(px(panel_size));
    if limit {
        left = left.size_range(px(120.)..px(320.));
    }
    left = left.child(panel("左侧面板（120~320px）", muted));

    let content = v_flex()
        .gap_5()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("水平布局：拖动中间分隔条调整左右面板宽度。"),
        )
        .child(
            h_resizable("demo-resizable-h")
                .size(px(180.))
                .child(left)
                .child(panel("右侧面板（自适应）", accent)),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("垂直布局：拖动分隔条调整上下面板高度，也可继续嵌套面板组。"),
        )
        .child(
            v_resizable("demo-resizable-v")
                .size(px(160.))
                .child(
                    resizable_panel()
                        .size(px(70.))
                        .child(panel("顶部面板", muted)),
                )
                .child(panel("底部面板", accent)),
        );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Resizable 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("可调整面板组用于侧边栏、编辑器等需要用户自行分配空间的布局。"),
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
                .child("`h_resizable` / `v_resizable` 决定拖动方向；面板的 `.size_range(..)` 限定最小与最大尺寸。"),
        )
}

crate::component_test!("resizable");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "resizable",
            &[("resizable-limit", true)],
            &[("resizable-panel-size", &["120", "180", "240"], 1)],
            cx,
        )
        .await;
    }
}
