//! DatePicker 日期选择器示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/date-picker/
//! 要点：`DatePickerState::new(window, cx)` 创建单日期状态，`range(...)` 创建范围状态；
//! `DatePicker::new(&state)` 渲染，可配置日期格式、占位符、预设与显示月数。
//! 顶部配置项实时切换清空按钮与日期格式。

use crate::example::ComponentExample;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    date_picker::{DatePicker, DatePickerState},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("date-picker-cleanable", "cleanable", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "date-picker-format",
    "format",
    &["%Y-%m-%d", "%d/%m/%Y", "%Y年%m月%d日"],
    0,
)];

/// 延迟创建状态：状态构造需要 `&mut Window`，而示例入口只提供 `Context`。
struct DatePickerDemo {
    state: Option<Entity<DatePickerState>>,
    date_format: &'static str,
    cleanable: bool,
}

impl Render for DatePickerDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.state.is_none() {
            let date_format = self.date_format;
            self.state =
                Some(cx.new(|cx| DatePickerState::new(window, cx).date_format(date_format)));
        }
        let state = self.state.as_ref().expect("date picker state");
        v_flex().w(px(320.)).child(
            DatePicker::new(state)
                .placeholder("请选择日期")
                .cleanable(self.cleanable),
        )
    }
}

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let cleanable = example.options.flag("date-picker-cleanable", true);
    let format_ix = example.options.choice("date-picker-format", 0);
    let date_format = ["%Y-%m-%d", "%d/%m/%Y", "%Y年%m月%d日"][format_ix];
    let options = example.options_panel(cx, FLAGS, CHOICES);

    let content = cx.new(|_| DatePickerDemo {
        state: None,
        date_format,
        cleanable,
    });
    let tip = "DatePickerState::new(window, cx) 创建状态；.date_format(...) 设置格式；DatePicker::new(&state) 渲染；.cleanable(true) 显示清空按钮。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("DatePicker 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("日期选择器通过日历弹层选择单个日期或日期范围，支持格式化、清空与快捷预设。"),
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

crate::component_test!("date-picker");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "date-picker",
            &[("date-picker-cleanable", true)],
            &[(
                "date-picker-format",
                &["%Y-%m-%d", "%d/%m/%Y", "%Y年%m月%d日"],
                0,
            )],
            cx,
        )
        .await;
    }
}
