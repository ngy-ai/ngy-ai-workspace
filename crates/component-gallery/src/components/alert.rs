//! 警告提示（Alert）示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/alert/
//! 要点：`Alert::info/success/warning/error` 创建四种语义提示，`.title(...)` 设置标题，
//! `.on_close(...)` 显示关闭按钮，`.banner()` 切换为无边框横幅样式。
//! 顶部配置项控制第一条提示的标题、关闭按钮与横幅样式。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, alert::Alert, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("alert-show-title", "show_title", true),
    ("alert-dismissible", "dismissible", true),
    ("alert-banner", "banner", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_title = example.options.flag("alert-show-title", true);
    let dismissible = example.options.flag("alert-dismissible", true);
    let banner = example.options.flag("alert-banner", false);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let first = Alert::info("alert-info", "系统将在周五 22:00 进行例行维护。");
    let first = if show_title {
        first.title("信息")
    } else {
        first
    };
    let first = if dismissible {
        first.on_close(cx.listener(|this, _, _, cx| {
            this.last_action = Some("关闭了信息提示".to_string());
            cx.notify();
        }))
    } else {
        first
    };
    let first = if banner { first.banner() } else { first };

    let content = v_flex()
        .gap_3()
        .child(first)
        .child(Alert::success("alert-success", "你的修改已经成功保存。").title("成功"))
        .child(Alert::warning("alert-warning", "磁盘空间不足，请及时清理。").title("警告"))
        .child(Alert::error("alert-error", "提交失败，请稍后再试。").title("错误"))
        .child(Alert::new("alert-banner", "这是一条横幅样式的提示。").banner());

    let tip = format!(
        "最近操作：{}。Alert::info/success/warning/error 对应四种语义；.title(...) 加标题，.on_close(...) 加关闭按钮。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Alert 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("警告提示用于向用户传达一条独立的信息，支持信息、成功、警告、错误四种语义外观。顶部选项实时切换第一条提示的样式。"),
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

crate::component_test!("alert");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "alert",
            &[
                ("alert-show-title", true),
                ("alert-dismissible", true),
                ("alert-banner", false),
            ],
            &[],
            cx,
        )
        .await;
    }
}
