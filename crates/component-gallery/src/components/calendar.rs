//! Calendar 日历示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/calendar/
//! 要点：`CalendarState::new(window, cx)` 管理选择与导航，`Calendar::new(&state)` 渲染；
//! 支持单日期/范围选择、多月视图与禁用日期匹配器。
//! 顶部配置项控制显示月份数与日历尺寸。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    calendar::{Calendar, CalendarState},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[
    ("calendar-months", "months", &["1", "2"], 0),
    ("calendar-size", "size", &["Small", "Medium", "Large"], 1),
];

/// 延迟创建状态：状态构造需要 `&mut Window`，而示例入口只提供 `Context`。
struct CalendarDemo {
    state: Option<Entity<CalendarState>>,
    months: usize,
    size: usize,
}

impl Render for CalendarDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.state.is_none() {
            self.state = Some(cx.new(|cx| CalendarState::new(window, cx)));
        }
        let state = self.state.as_ref().expect("calendar state");
        let calendar = Calendar::new(state).number_of_months(self.months);
        let calendar = match self.size {
            0 => calendar.small(),
            2 => calendar.large(),
            _ => calendar,
        };
        v_flex().child(calendar)
    }
}

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let months = example.options.choice("calendar-months", 0) + 1;
    let size = example.options.choice("calendar-size", 1);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let content = cx.new(|_| CalendarDemo {
        state: None,
        months,
        size,
    });

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Calendar 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("日历支持月份/年份导航、单日期与范围选择，并可通过 Matcher 禁用特定日期。顶部选项实时切换月份数与尺寸。"),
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
                .child("CalendarState::new(window, cx) 创建状态；Calendar::new(&state) 渲染；.number_of_months(2) 显示两个月；.disabled_matcher(...) 禁用日期。"),
        )
}

crate::component_test!("calendar");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "calendar",
            &[],
            &[
                ("calendar-months", &["1", "2"], 0),
                ("calendar-size", &["Small", "Medium", "Large"], 1),
            ],
            cx,
        )
        .await;
    }
}
