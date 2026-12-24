//! Sheet 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/sheet/
//! 要点：通过 `window.open_sheet(cx, ...)`（默认从右侧）打开侧边面板；
//! `.title(...)`/`.footer(...)` 设置首尾区域，`.size(...)` 调整宽度，`.child(...)` 添加面板内容。
//! 顶部配置项切换面板宽度与底部操作区。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("sheet-footer", "footer", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("sheet-size", "size", &["320", "400", "520"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let size_index = example.options.choice("sheet-size", 1);
    let sheet_width = match size_index {
        0 => 320.,
        1 => 400.,
        _ => 520.,
    };
    let footer = example.options.flag("sheet-footer", true);

    let content = h_flex().gap_3().child(
        Button::new("sheet-open")
            .primary()
            .label("打开侧边面板")
            .on_click(move |_, window, cx| {
                let sheet_width = sheet_width;
                let footer = footer;
                window.open_sheet(cx, move |sheet, _, sheet_cx| {
                    let mut sheet = sheet.title("详细信息").size(px(sheet_width)).child(
                        v_flex()
                            .gap_2()
                            .child("这里展示与主内容关联的详情。")
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(sheet_cx.theme().muted_foreground)
                                    .child("面板从窗口边缘滑入，点击遮罩或关闭按钮可收起。"),
                            ),
                    );
                    if footer {
                        sheet = sheet.footer(
                            h_flex()
                                .justify_end()
                                .child(Button::new("sheet-close").label("关闭").outline()),
                        );
                    }
                    sheet
                });
            }),
    );

    let tip = format!(
        "最近操作：{}。Sheet 通过 window.open_sheet 打开，.size(...) 调整宽度，.footer(...) 放置底部操作区。",
        example.last_action.as_deref().unwrap_or("无")
    );
    let options = example.options_panel(cx, FLAGS, CHOICES);

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Sheet 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("侧边面板从窗口一侧滑入，承载Secondary内容或表单，同时保留主界面的上下文。"),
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

crate::component_test!("sheet");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "sheet",
            &[("sheet-footer", true)],
            &[("sheet-size", &["320", "400", "520"], 1)],
            cx,
        )
        .await;
    }
}
