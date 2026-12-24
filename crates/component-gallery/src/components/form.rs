//! Form 表单示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/form/
//! 要点：`v_form()` 创建纵向表单，`.child(field()...)` 添加字段，
//! `.label()/.description()/.required()` 描述字段，`.footer(...)` 添加底部操作区。
//! 顶部配置项实时切换必填标记、列数与底部操作区。

use crate::example::ComponentExample;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    form::{field, v_form},
    input::Input,
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("form-required", "required", true),
    ("form-footer", "footer", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[("form-columns", "columns", &["1", "2"], 0)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let required = example.options.flag("form-required", true);
    let show_footer = example.options.flag("form-footer", false);
    let columns = example.options.choice("form-columns", 0) + 1;
    let options = example.options_panel(cx, FLAGS, CHOICES);

    let mut form = v_form()
        .columns(columns)
        .child(
            field()
                .label("用户名")
                .description("用于登录的唯一标识")
                .required(required)
                .child(Input::new(&example.input)),
        )
        .child(
            field()
                .label("通知邮箱")
                .description("接收系统通知的地址")
                .child("user@example.com"),
        )
        .child(
            field()
                .label("个人简介")
                .description("一段简短的自我介绍")
                .child("热爱 Rust 与桌面应用开发。"),
        );
    if show_footer {
        form = form.footer(Button::new("form-submit").primary().label("提交"));
    }
    let content = form;
    let tip = format!(
        "当前输入：{}。v_form() 创建纵向表单；field() 创建字段；.label()/.description()/.required() 描述字段。",
        example.input.read(cx).value()
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Form 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            "Form 以一致的布局组织标签与控件，字段可附带说明、必填标记和校验错误。",
                        ),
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

crate::component_test!("form");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "form",
            &[("form-required", true), ("form-footer", false)],
            &[("form-columns", &["1", "2"], 0)],
            cx,
        )
        .await;
    }
}
