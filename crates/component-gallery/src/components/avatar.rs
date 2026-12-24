//! Avatar 头像
//!
//! 参考：https://gpui-kit.com/zh-CN/component/avatar/
//! 要点：`Avatar::new().name(...)` 用姓名首字母生成头像，`.src(...)` 设置图片，
//! `.placeholder(...)` 自定义占位图标，`Sizable` 控制尺寸；`AvatarGroup` 排列头像组。
//! 顶部配置项控制首字母头像尺寸与占位图标区是否显示。

use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    avatar::{Avatar, AvatarGroup},
    h_flex, v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("avatar-show-placeholder", "show_placeholder", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "avatar-size",
    "size",
    &["XSmall", "Small", "Medium", "Large"],
    2,
)];

fn sized_avatar(size: usize, name: &'static str) -> Avatar {
    let avatar = Avatar::new().name(name);
    match size {
        0 => avatar.xsmall(),
        1 => avatar.small(),
        3 => avatar.large(),
        _ => avatar,
    }
}

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let size = example.options.choice("avatar-size", 2);
    let show_placeholder = example.options.flag("avatar-show-placeholder", true);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let mut content = v_flex().gap_6().child(
        v_flex()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("姓名首字母头像与不同尺寸"),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .child(Avatar::new().name("Jason Lee").xsmall())
                    .child(Avatar::new().name("Jason Lee").small())
                    .child(sized_avatar(size, "Jason Lee"))
                    .child(Avatar::new().name("Jason Lee").large()),
            ),
    );

    if show_placeholder {
        content = content.child(
            v_flex()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("无姓名时使用占位图标（.src(图片地址) 可加载真实图片）"),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_3()
                        .child(Avatar::new().placeholder(IconName::Star))
                        .child(Avatar::new().placeholder(IconName::Heart).small()),
                ),
        );
    }

    content = content.child(
        v_flex()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("头像组 AvatarGroup"),
            )
            .child(
                AvatarGroup::new()
                    .small()
                    .child(Avatar::new().name("Alex"))
                    .child(Avatar::new().name("Taylor"))
                    .child(Avatar::new().name("Sam"))
                    .child(Avatar::new().name("Jamie")),
            ),
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Avatar 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("头像用于表示用户或实体，支持姓名缩写、图片与占位图标，并可组合成头像组。顶部选项实时切换头像尺寸。"),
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
                .child("Avatar::new().name(...) 生成姓名缩写，.src(...) 加载图片，.placeholder(...) 设置占位图标。"),
        )
}

crate::component_test!("avatar");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "avatar",
            &[("avatar-show-placeholder", true)],
            &[("avatar-size", &["XSmall", "Small", "Medium", "Large"], 2)],
            cx,
        )
        .await;
    }
}
