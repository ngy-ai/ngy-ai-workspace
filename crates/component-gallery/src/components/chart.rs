//! Chart 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/chart/
//! 要点：LineChart/BarChart/PieChart 由数据直接构建，`.x/.y/.value` 映射字段，
//! `.stroke/.dot/.outer_radius` 设置样式，自带坐标轴、网格与悬浮提示。
//! 顶部配置项控制折线数据点与坐标轴是否显示。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    chart::{BarChart, LineChart, PieChart},
    h_flex, v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("chart-line-dots", "line_dots", true),
    ("chart-axes", "axes", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

#[derive(Clone)]
struct Sale {
    month: &'static str,
    amount: f64,
}

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let dots = example.options.flag("chart-line-dots", true);
    let axes = example.options.flag("chart-axes", true);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let data = vec![
        Sale {
            month: "一月",
            amount: 120.,
        },
        Sale {
            month: "二月",
            amount: 180.,
        },
        Sale {
            month: "三月",
            amount: 150.,
        },
        Sale {
            month: "四月",
            amount: 220.,
        },
    ];
    let mut line = LineChart::new(data.clone())
        .x(|d| d.month)
        .y(|d| d.amount)
        .stroke(cx.theme().chart_1)
        .x_axis(axes)
        .y_axis(axes);
    if dots {
        line = line.dot();
    }
    let content = v_flex()
        .w_full()
        .gap_4()
        .child(div().h(px(150.)).child(line))
        .child(
            h_flex()
                .gap_6()
                .child(
                    div().w(px(240.)).h(px(140.)).child(
                        BarChart::new(data.clone())
                            .band(|d| d.month)
                            .value(|d| d.amount)
                            .value_axis(axes),
                    ),
                )
                .child(
                    div().w(px(140.)).h(px(140.)).child(
                        PieChart::new(data)
                            .value(|d| d.amount as f32)
                            .outer_radius(60.),
                    ),
                ),
        );

    let tip = format!(
        "最近操作：{}。LineChart::new(data).x(|d| ...).y(|d| ...).stroke(color).dot() 创建折线图；BarChart 用 .band/.value；PieChart 用 .value/.outer_radius。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Chart 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Chart 提供折线、柱状、饼图等开箱即用的图表，数据映射由闭包完成。顶部选项实时切换数据点与坐标轴。"),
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

crate::component_test!("chart");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "chart",
            &[("chart-line-dots", true), ("chart-axes", true)],
            &[],
            cx,
        )
        .await;
    }
}
