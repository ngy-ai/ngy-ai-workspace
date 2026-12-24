//! Shimmer 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/shimmer/
//! 要点：`ShimmerText::new(...)` 创建扫光加载文本，
//! `.with_shimmer_style(...)` 复用配置；系统开启减少动态效果时自动退化为普通文本。
//! 顶部配置项切换默认文本的扫光时长、方向与播放次数。

use std::time::Duration;

use crate::example::ComponentExample;
use gpui_kit::component::shimmer::{ShimmerStyle, ShimmerText};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("shimmer-reverse", "reverse", false),
    ("shimmer-once", "once", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("shimmer-duration", "duration", &["1s", "2s", "3s"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let reverse = example.options.flag("shimmer-reverse", false);
    let once = example.options.flag("shimmer-once", false);
    let duration_index = example.options.choice("shimmer-duration", 1);
    let duration_secs = match duration_index {
        0 => 1,
        1 => 2,
        _ => 3,
    };

    let loading_style = ShimmerStyle::new()
        .duration(Duration::from_secs(3))
        .highlight_color(cx.theme().primary)
        .spread(0.45);
    let muted = cx.theme().muted_foreground;

    let content = v_flex()
        .gap_4()
        .child(
            div()
                .text_sm()
                .text_color(muted)
                .child("默认样式：主题感知高亮，2 秒一轮，循环播放。"),
        )
        .child(
            ShimmerText::new("正在思考…")
                .text_xl()
                .font_semibold()
                .duration(Duration::from_secs(duration_secs))
                .reverse(reverse)
                .once(once),
        )
        .child(
            div()
                .text_sm()
                .text_color(muted)
                .child("复用 `ShimmerStyle`：自定义时长、高亮色与高亮宽度。"),
        )
        .child(
            ShimmerText::new("正在加载项目数据…")
                .text_base()
                .text_color(muted)
                .with_shimmer_style(loading_style),
        )
        .child(
            div()
                .text_sm()
                .text_color(muted)
                .child("直接配置：反向扫光、固定 48px 半宽、只播放一次。"),
        )
        .child(
            ShimmerText::new("上传中…")
                .text_sm()
                .duration(Duration::from_millis(900))
                .spread(px(48.))
                .reverse(true)
                .once(true),
        );
    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "文本颜色与高亮色默认跟随主题；`cx.reduce_motion()` 为真时只显示静态文字。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Shimmer 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Shimmer 用于表达加载状态，扫光方向、速度与宽度都可以按语义调整。"),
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

crate::component_test!("shimmer");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "shimmer",
            &[("shimmer-reverse", false), ("shimmer-once", false)],
            &[("shimmer-duration", &["1s", "2s", "3s"], 1)],
            cx,
        )
        .await;
    }
}
