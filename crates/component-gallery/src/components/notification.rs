//! Notification 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/notification/
//! 要点：通过 `window.push_notification(note, cx)` 推送通知；
//! `Notification::info/success/warning/error(...)` 快速构造不同类型，`.title(...)` 设置标题，
//! `.autohide(...)` 控制自动消失，`.action(...)` 添加操作按钮。
//! 顶部配置项实时切换自动消失与弹出位置。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, WindowExt as _, button::Button, h_flex, notification::Notification, v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("notification-autohide", "autohide", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "notification-placement",
    "placement",
    &["TopRight", "TopLeft", "BottomRight", "BottomLeft"],
    0,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let autohide = example.options.flag("notification-autohide", true);
    let placement_index = example.options.choice("notification-placement", 0);
    let placement = match placement_index {
        1 => Anchor::TopLeft,
        2 => Anchor::BottomRight,
        3 => Anchor::BottomLeft,
        _ => Anchor::TopRight,
    };

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let content = h_flex()
        .flex_wrap()
        .gap_3()
        .child(Button::new("note-info").label("信息").on_click(cx.listener(
            move |this, _, window, cx| {
                window.push_notification(
                    Notification::info("这是一条普通信息。")
                        .title("提示")
                        .autohide(autohide)
                        .placement(placement),
                    cx,
                );
                this.last_action = Some("信息通知".to_string());
                cx.notify();
            },
        )))
        .child(
            Button::new("note-success")
                .label("成功")
                .on_click(cx.listener(move |this, _, window, cx| {
                    window.push_notification(
                        Notification::success("保存成功。")
                            .title("操作完成")
                            .autohide(autohide)
                            .placement(placement),
                        cx,
                    );
                    this.last_action = Some("成功通知".to_string());
                    cx.notify();
                })),
        )
        .child(
            Button::new("note-warning")
                .label("警告")
                .on_click(cx.listener(move |this, _, window, cx| {
                    window.push_notification(
                        Notification::warning("磁盘空间不足。")
                            .title("警告")
                            .autohide(autohide)
                            .placement(placement),
                        cx,
                    );
                    this.last_action = Some("警告通知".to_string());
                    cx.notify();
                })),
        )
        .child(
            Button::new("note-error")
                .label("错误")
                .on_click(cx.listener(move |this, _, window, cx| {
                    window.push_notification(
                        Notification::error("同步失败，请重试。")
                            .title("错误")
                            .autohide(autohide)
                            .placement(placement),
                        cx,
                    );
                    this.last_action = Some("错误通知".to_string());
                    cx.notify();
                })),
        );

    let tip = format!(
        "最近操作：{}。通知默认数秒后自动消失；.autohide(false) 可让它常驻，直到用户关闭。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Notification 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("通知以轻量浮层提示操作结果，不打断用户当前工作，常用于保存、同步等后台反馈。"),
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

crate::component_test!("notification");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "notification",
            &[("notification-autohide", true)],
            &[(
                "notification-placement",
                &["TopRight", "TopLeft", "BottomRight", "BottomLeft"],
                0,
            )],
            cx,
        )
        .await;
    }
}
