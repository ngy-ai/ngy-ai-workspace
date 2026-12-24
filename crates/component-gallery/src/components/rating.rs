//! Rating 评分示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/rating/
//! 要点：`Rating::new(id).value(n).max(m)` 设置初始值与星星总数；
//! `.color(...)` 自定义高亮色，`.on_click(...)` 收到新的评分 &usize。
//! 顶部配置项实时切换只读状态、星星总数与高亮颜色。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, rating::Rating, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("rating-disabled", "disabled", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[
    ("rating-max", "max", &["5", "10"], 0),
    (
        "rating-color",
        "color",
        &["默认", "主色", "成功", "警告"],
        0,
    ),
];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let disabled = example.options.flag("rating-disabled", false);
    let max_index = example.options.choice("rating-max", 0);
    let color_index = example.options.choice("rating-color", 0);
    let max = [5usize, 10][max_index];

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let mut first = Rating::new("demo-rating")
        .value(4)
        .max(max)
        .disabled(disabled)
        .on_click(cx.listener(|this, value, _, cx| {
            this.last_action = Some(format!("评分为 {} 星", value));
            cx.notify();
        }));
    first = match color_index {
        1 => first.color(cx.theme().primary),
        2 => first.color(cx.theme().success),
        3 => first.color(cx.theme().warning),
        _ => first,
    };
    let content = v_flex()
        .w_full()
        .gap_4()
        .child(first)
        .child(Rating::new("demo-rating-max10").value(7).max(10))
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("点击星星评分，再次点击当前值可取消该评分。"),
        );
    let tip = format!(
        "最近点击：{}。Rating::new(id).value(n).max(m) 设置评分；.on_click(...) 收到 &usize；.disabled(true) 只读展示。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Rating 评分"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("评分组件以星星展示并收集用户的等级评价。"),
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

crate::component_test!("rating");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "rating",
            &[("rating-disabled", false)],
            &[
                ("rating-max", &["5", "10"], 0),
                ("rating-color", &["默认", "主色", "成功", "警告"], 0),
            ],
            cx,
        )
        .await;
    }
}
