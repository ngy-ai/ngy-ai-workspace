//! 图片（Image）示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/image/
//! 要点：`img(source)` 创建图片元素，`.object_fit(...)` 控制裁剪方式，
//! `.with_loading(...)` / `.with_fallback(...)` 提供加载中与失败占位，远程图片需要 `.id(...)`。
//! 顶部配置项实时切换裁剪方式、圆角与加载占位。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("image-rounded", "rounded", true),
    ("image-placeholders", "placeholders", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "image-object-fit",
    "object_fit",
    &["Contain", "Cover", "Fill", "ScaleDown", "None"],
    0,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let rounded = example.options.flag("image-rounded", true);
    let placeholders = example.options.flag("image-placeholders", true);
    let fit_index = example.options.choice("image-object-fit", 0);
    let fit = match fit_index {
        0 => ObjectFit::Contain,
        1 => ObjectFit::Cover,
        2 => ObjectFit::Fill,
        3 => ObjectFit::ScaleDown,
        _ => ObjectFit::None,
    };
    let fit_label = ["Contain", "Cover", "Fill", "ScaleDown", "None"][fit_index];

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let mut first = img("icons/inbox.svg")
        .id("img-icon")
        .size(px(72.))
        .object_fit(fit);
    if rounded {
        first = first.rounded_lg();
    }
    if placeholders {
        first = first
            .with_loading(|| div().size_full().child("加载中…").into_any_element())
            .with_fallback(|| div().size_full().child("图片不可用").into_any_element());
    }

    let mut second = img("images/banner.webp")
        .id("img-banner")
        .w(px(240.))
        .aspect_ratio(16. / 9.)
        .object_fit(ObjectFit::Cover);
    if rounded {
        second = second.rounded_lg();
    }
    if placeholders {
        second = second
            .with_loading(|| div().size_full().child("加载中…").into_any_element())
            .with_fallback(|| div().size_full().child("图片不可用").into_any_element());
    }

    let content = h_flex()
        .items_start()
        .flex_wrap()
        .gap_4()
        .child(
            v_flex()
                .gap_1()
                .child(first)
                .child(div().text_xs().child(format!("{fit_label} · 固定尺寸"))),
        )
        .child(
            v_flex()
                .gap_1()
                .child(second)
                .child(div().text_xs().child("Cover · 16:9")),
        );

    let tip = format!(
        "最近操作：{}。source 可以是 asset key、本地路径或 URL；远程图片用 .id(...) 才能显示加载状态。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Image 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("图片组件按 asset key、路径或 URL 加载图像，支持对象填充方式与加载占位。顶部选项实时切换裁剪与占位。"),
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

crate::component_test!("image");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "image",
            &[("image-rounded", true), ("image-placeholders", true)],
            &[(
                "image-object-fit",
                &["Contain", "Cover", "Fill", "ScaleDown", "None"],
                0,
            )],
            cx,
        )
        .await;
    }
}
