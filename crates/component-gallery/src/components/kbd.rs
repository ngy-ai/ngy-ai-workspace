//! 快捷键标签（Kbd）示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/kbd/
//! 要点：`Kbd::new(Keystroke)` 显示平台化的按键组合，`Kbd::label(...)` 显示任意提示文本，
//! `.outline()` 切换为描边样式，`.appearance(false)` 只输出纯文本。
//! 顶部配置项实时切换描边样式与纯文本外观。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, kbd::Kbd, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("kbd-outline", "outline", true),
    ("kbd-plain", "plain_text", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let outline = example.options.flag("kbd-outline", true);
    let plain = example.options.flag("kbd-plain", true);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let save = Keystroke::parse("ctrl-s").unwrap();
    let palette = Keystroke::parse("ctrl-shift-p").unwrap();

    let mut palette_kbd = Kbd::new(palette);
    if outline {
        palette_kbd = palette_kbd.outline();
    }
    let mut move_kbd = Kbd::label("↑↓");
    if outline {
        move_kbd = move_kbd.outline();
    }
    let mut plain_kbd = Kbd::label("Enter / Tab");
    if plain {
        plain_kbd = plain_kbd.appearance(false);
    }

    let content = h_flex()
        .items_center()
        .flex_wrap()
        .gap_3()
        .child(div().text_sm().child("保存"))
        .child(Kbd::new(save))
        .child(div().text_sm().child("命令面板"))
        .child(palette_kbd)
        .child(div().text_sm().child("关闭"))
        .child(Kbd::label("Esc"))
        .child(div().text_sm().child("移动"))
        .child(move_kbd)
        .child(div().text_sm().child("纯文本"))
        .child(plain_kbd);

    let tip = format!(
        "最近操作：{}。Kbd 会按当前平台格式化 Keystroke（Windows 用 + 连接，macOS 用符号），label 用于非单个按键的提示。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Kbd 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("快捷键标签用于在界面上提示键位，能根据平台自动显示正确的修饰键符号。顶部选项实时切换描边与纯文本外观。"),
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

crate::component_test!("kbd");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "kbd",
            &[("kbd-outline", true), ("kbd-plain", true)],
            &[],
            cx,
        )
        .await;
    }
}
