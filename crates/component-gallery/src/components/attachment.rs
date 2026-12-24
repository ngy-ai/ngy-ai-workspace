//! 附件（Attachment）示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/attachment/
//! 要点：`Attachment::new()` 组合 media/content/actions 三个插槽，
//! `.status(...)` 表示上传状态，`.progress(...)` 显示上传进度，`.on_remove(...)` 添加移除按钮。
//! 顶部配置项控制第一条附件的状态、操作区与移除按钮。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    attachment::{
        Attachment, AttachmentActions, AttachmentContent, AttachmentDescription, AttachmentMedia,
        AttachmentStatus, AttachmentTitle,
    },
    button::{Button, ButtonVariants as _},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("attachment-show-actions", "show_actions", true),
    ("attachment-show-remove", "show_remove", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("attachment-status", "status", &["Complete", "Uploading"], 0)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let status_choice = example.options.choice("attachment-status", 0);
    let show_actions = example.options.flag("attachment-show-actions", true);
    let show_remove = example.options.flag("attachment-show-remove", true);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let status = if status_choice == 1 {
        AttachmentStatus::Uploading
    } else {
        AttachmentStatus::Complete
    };
    let mut complete = Attachment::new()
        .id("att-report")
        .status(status)
        .media(AttachmentMedia::new().child(Icon::new(IconName::File)))
        .content(
            AttachmentContent::new()
                .title(AttachmentTitle::new("季度报告.pdf"))
                .description(AttachmentDescription::new("2.4 MB · 已完成")),
        );
    if show_actions {
        complete = complete.actions(
            AttachmentActions::new().child(
                Button::new("att-open")
                    .ghost()
                    .xsmall()
                    .label("打开")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.last_action = Some("打开附件".to_string());
                        cx.notify();
                    })),
            ),
        );
    }
    if show_remove {
        complete = complete.on_remove(cx.listener(|this, _, _, cx| {
            this.last_action = Some("移除附件".to_string());
            cx.notify();
        }));
    }

    let uploading = Attachment::new()
        .id("att-upload")
        .status(AttachmentStatus::Uploading)
        .progress(60.0)
        .media(AttachmentMedia::new().child(Icon::new(IconName::Image)))
        .content(
            AttachmentContent::new()
                .title(AttachmentTitle::new("封面.png"))
                .description(AttachmentDescription::new("正在上传…")),
        );

    let content = v_flex().gap_4().child(complete).child(uploading);
    let tip = format!(
        "最近操作：{}。Attachment 由 media/content/actions 三个插槽组成，status 决定生命周期状态。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Attachment 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("附件卡片用于展示文件、图片及其上传状态，可组合预览、元信息与操作按钮。顶部选项实时切换第一条附件的呈现。"),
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

crate::component_test!("attachment");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "attachment",
            &[
                ("attachment-show-actions", true),
                ("attachment-show-remove", true),
            ],
            &[("attachment-status", &["Complete", "Uploading"], 0)],
            cx,
        )
        .await;
    }
}
