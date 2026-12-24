//! Skeleton 骨架屏
//!
//! 参考：https://gpui-kit.com/zh-CN/component/skeleton/
//! 要点：`Skeleton::new()` 创建脉冲占位块，配合 `.w()/.h()/.rounded_full()` 拼出加载态，
//! `.secondary()` 使用次要颜色。动画在低动态偏好下自动静止。
//! 顶部配置项切换头像行与标题骨架宽度。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, skeleton::Skeleton, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("skeleton-avatar", "avatar", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("skeleton-width", "width", &["120", "160", "200"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let avatar = example.options.flag("skeleton-avatar", true);
    let width_index = example.options.choice("skeleton-width", 1);
    let title_width = match width_index {
        0 => 120.,
        1 => 160.,
        _ => 200.,
    };

    let mut avatar_row = h_flex().items_center().gap_3();
    if avatar {
        avatar_row = avatar_row.child(Skeleton::new().w(px(40.)).h(px(40.)).rounded_full());
    }
    avatar_row = avatar_row.child(
        v_flex()
            .gap_2()
            .child(Skeleton::new().w(px(title_width)).h(px(12.)))
            .child(Skeleton::new().w(px(120.)).h(px(10.)).secondary()),
    );

    let content = v_flex().gap_6().child(avatar_row).child(
        v_flex()
            .gap_2()
            .child(Skeleton::new().w(px(280.)).h(px(12.)))
            .child(Skeleton::new().w(px(240.)).h(px(12.)))
            .child(Skeleton::new().w(px(200.)).h(px(12.)).secondary()),
    );
    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "Skeleton::new() 创建占位块，用 .w()/.h() 设定尺寸，.rounded_full() 做圆形头像，.secondary() 用次要颜色。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Skeleton 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("骨架屏在数据加载期间展示内容的大致轮廓，减少页面跳动感。"),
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

crate::component_test!("skeleton");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "skeleton",
            &[("skeleton-avatar", true)],
            &[("skeleton-width", &["120", "160", "200"], 1)],
            cx,
        )
        .await;
    }
}
