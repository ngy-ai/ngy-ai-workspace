//! RootView 根视图示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/root/
//! 要点：`gpui_kit::open_window` 自动用 `Root` 包裹应用视图，提供主题、对话框、
//! 侧边面板、通知与焦点遍历等窗口级能力；应用通过 `cx.theme()` 读取当前主题。
//!
//! ```ignore
//! gpui_kit::init(cx);
//! gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
//!     cx.new(|_| MyView)
//! }).detach_and_log_err(cx);
//! ```
//! 顶部配置项实时切换色块边框与强调色。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("root-view-bordered", "bordered", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "root-view-color",
    "color",
    &["Primary", "Success", "Warning", "Danger"],
    0,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let bordered = example.options.flag("root-view-bordered", true);
    let color_index = example.options.choice("root-view-color", 0);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let theme = cx.theme();
    let accent = match color_index {
        1 => theme.success,
        2 => theme.warning,
        3 => theme.danger,
        _ => theme.primary,
    };
    let mut swatch_bg = div().size_12().rounded(theme.radius).bg(theme.background);
    if bordered {
        swatch_bg = swatch_bg.border_1().border_color(theme.border);
    }
    let mut swatch_accent = div().size_12().rounded(theme.radius).bg(accent);
    if bordered {
        swatch_accent = swatch_accent.border_1().border_color(theme.border);
    }

    let content = v_flex()
        .gap_4()
        .child(div().text_sm().text_color(theme.muted_foreground).child(
            "本示例窗口由 open_window 创建，其内容被包裹在 Root 中；下面直接读取 Root 提供的主题。",
        ))
        .child(
            h_flex()
                .gap_4()
                .items_center()
                .child(swatch_bg)
                .child(swatch_accent),
        )
        .child(div().text_sm().child(format!(
            "主色：{:?}；背景：{:?}；圆角：{:?}；字号：{:?}",
            theme.primary, theme.background, theme.radius, theme.font_size
        )));

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("RootView 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("Root 是窗口的根视图，承载主题、对话框、侧边面板、通知与键盘遍历等窗口级能力。"),
                ),
        )
        .child(options)
        .child(
            div()
                .w_full()
                .p_6()
                .rounded_xl()
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .child(content),
        )
        .child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child("先调用 gpui_kit::init(cx)，再用 gpui_kit::open_window 创建窗口；open_window 会自动包裹 Root，应用只需渲染自身视图。"),
        )
}

crate::component_test!("root-view");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "root-view",
            &[("root-view-bordered", true)],
            &[(
                "root-view-color",
                &["Primary", "Success", "Warning", "Danger"],
                0,
            )],
            cx,
        )
        .await;
    }
}
