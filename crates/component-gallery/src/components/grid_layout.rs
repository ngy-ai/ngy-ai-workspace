//! 网格布局（GridLayout）示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/grid-layout/
//! 要点：`GridLayoutState::new(cx)` 配置列数、碰撞与拖拽缩放，`default_areas(...)` 定义初始位置，
//! `grid_layout(id, &state, cx)` 构建元素，`.item(GridItem::new(...))` 放置每个卡片。
//! 顶部配置项实时切换拖拽、缩放、碰撞与紧凑方向。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    grid_layout::{GridArea, GridItem, GridLayoutState, grid_layout},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("grid-layout-draggable", "draggable", true),
    ("grid-layout-resizable", "resizable", true),
    ("grid-layout-prevent-collision", "prevent_collision", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "grid-layout-compaction",
    "compaction",
    &["None", "Vertical", "Horizontal"],
    1,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let draggable = example.options.flag("grid-layout-draggable", true);
    let resizable = example.options.flag("grid-layout-resizable", true);
    let prevent_collision = example.options.flag("grid-layout-prevent-collision", false);
    let compaction_index = example.options.choice("grid-layout-compaction", 1);
    let compaction = match compaction_index {
        0 => None,
        1 => Some(Axis::Vertical),
        _ => Some(Axis::Horizontal),
    };

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let state = cx.new(move |cx| {
        GridLayoutState::new(cx)
            .cols(6)
            .compaction(compaction)
            .prevent_collision(prevent_collision)
            .draggable(draggable)
            .resizable(resizable)
            .default_areas([
                GridArea::new("revenue").col_span(3).row_span(2),
                GridArea::new("orders").col(3).col_span(3).row_span(1),
                GridArea::new("visitors")
                    .col(3)
                    .row(1)
                    .col_span(3)
                    .row_span(1),
            ])
    });

    let card = |text: &'static str| {
        div()
            .size_full()
            .p_4()
            .rounded(cx.theme().radius_lg)
            .bg(cx.theme().muted)
            .child(text)
    };

    let content = grid_layout("demo-grid", &state, cx)
        .row_height(rems(3.))
        .gap_3()
        .item(GridItem::new("revenue").child(card("收入卡片")))
        .item(GridItem::new("orders").child(card("订单卡片")))
        .item(GridItem::new("visitors").child(card("访客卡片")));

    let tip = format!(
        "最近操作：{}。GridLayoutState 的规则需在 default_areas 之前设置；拖拽或缩放结束会触发 GridLayoutEvent::Change。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("GridLayout 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("网格布局用于可拖拽、可缩放的仪表盘，卡片按网格行列排布并自动紧凑排列。顶部选项实时切换布局规则。"),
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

crate::component_test!("grid-layout");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "grid-layout",
            &[
                ("grid-layout-draggable", true),
                ("grid-layout-resizable", true),
                ("grid-layout-prevent-collision", false),
            ],
            &[(
                "grid-layout-compaction",
                &["None", "Vertical", "Horizontal"],
                1,
            )],
            cx,
        )
        .await;
    }
}
