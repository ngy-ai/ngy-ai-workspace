//! Plot 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/plot/
//! 要点：Plot 提供底层绘图原语——`ScaleLinear`/`ScalePoint` 完成数据到像素的映射，
//! `Grid` 画网格，`PlotAxis` 画坐标轴，`Line` 等 shape 负责实际绘制。
//! 顶部配置项实时切换网格线数量与数据点圆点。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    plot::{
        AxisText, Grid, PlotAxis,
        scale::{Scale, ScaleLinear, ScalePoint},
        shape::Line,
    },
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("plot-dots", "dots", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("plot-grid-lines", "grid_lines", &["2", "4", "6"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let dots = example.options.flag("plot-dots", true);
    let grid_index = example.options.choice("plot-grid-lines", 1);
    let grid_lines = [2usize, 4, 6][grid_index];

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let categories = ["一月", "二月", "三月", "四月"];
    let data = [
        ("一月", 18.0),
        ("二月", 42.0),
        ("三月", 30.0),
        ("四月", 56.0),
    ];

    let content = canvas(
        move |bounds, window, cx| {
            let width = bounds.size.width.as_f32();
            let baseline = bounds.size.height.as_f32() - px(28.).as_f32();
            let divisor = (grid_lines - 1) as f32;
            let x = ScalePoint::new(categories, [0., width]);
            let y = ScaleLinear::new(vec![0., 60.], [baseline, 0.]);

            // 网格线与坐标轴。
            Grid::new()
                .y((0..grid_lines).map(|i| px(baseline * i as f32 / divisor)))
                .stroke(cx.theme().chart_grid)
                .paint(&bounds, window);
            let labels = categories.iter().map(|c| {
                AxisText::new(*c, px(x.tick(c).unwrap_or(0.)), cx.theme().muted_foreground)
            });
            PlotAxis::new()
                .x(px(baseline))
                .x_label(labels)
                .stroke(cx.theme().border)
                .paint(&bounds, window, cx);

            // 先把数据映射为像素坐标，再交给 Line 绘制。
            let points: Vec<(f32, f32)> = data
                .iter()
                .map(|(label, value)| {
                    (
                        x.tick(label).unwrap_or(0.),
                        y.tick(value).unwrap_or(baseline),
                    )
                })
                .collect();
            let mut line = Line::new()
                .data(points)
                .x(|p: &(f32, f32)| Some(p.0))
                .y(|p: &(f32, f32)| Some(p.1))
                .stroke(cx.theme().chart_1)
                .stroke_width(px(2.));
            if dots {
                line = line.dot();
            }
            line.paint(&bounds, window);
        },
        |_, _, _, _| {},
    )
    .h(px(180.));

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Plot 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Plot 是图表的底层绘图层：自己组合比例尺、网格、坐标轴和形状，可定制任意图表。"),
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
                .child("ScalePoint/ScaleLinear 把值映射为像素；Grid::new().y(...).paint(...) 画网格；PlotAxis::new().x(...).x_label(...).paint(...) 画坐标轴；Line::new().data(...).x(...).y(...).paint(...) 画折线。"),
        )
}

// 该示例依赖无头测量循环，使用注册校验宏；顶部配置项由真实窗口渲染，
// 因此跳过 verify_example_options 以避免 render_frame 触发测量循环。
crate::component_test_registration!("plot");
