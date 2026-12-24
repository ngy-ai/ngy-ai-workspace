//! Tabs 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/tabs/
//! 要点：`.underline()` 切换为下划线样式，`.selected_index(i)` 控制选中项，
//! `.on_click(...)` 处理切换；选中项状态由 owner 持有。
//! 顶部配置项切换标签栏样式与标签数量。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    tab::{Tab, TabBar},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("tabs-underline", "underline", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[("tabs-count", "count", &["3", "4", "5"], 0)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let underline = example.options.flag("tabs-underline", true);
    let tab_count = [3usize, 4, 5][example.options.choice("tabs-count", 0)];

    let body = match example.active_tab {
        0 => "概览：展示关键指标与最近动态。",
        1 => "详情：展示完整信息与补充说明。",
        2 => "设置：调整偏好与选项。",
        3 => "更多：附加内容视图。",
        _ => "其他：扩展内容视图。",
    };

    let mut tab_bar = TabBar::new("example-tabs")
        .selected_index(example.active_tab)
        .on_click(cx.listener(|this, index, _, cx| {
            this.active_tab = *index;
            cx.notify();
        }));
    if underline {
        tab_bar = tab_bar.underline();
    }
    let labels = ["概览", "详情", "设置", "更多", "其他"];
    for label in labels.iter().take(tab_count) {
        tab_bar = tab_bar.child(Tab::new().label(*label));
    }

    let content = v_flex().w_full().gap_4().child(tab_bar).child(
        div()
            .p_4()
            .rounded_lg()
            .bg(cx.theme().muted.opacity(0.3))
            .child(body),
    );

    let tip = format!(
        "当前选中第 {} 项。TabBar::new(id).underline() 创建标签栏；.selected_index(i) 设置选中项；.on_click(...) 收到点击的索引。",
        example.active_tab + 1
    );

    let options = example.options_panel(cx, FLAGS, CHOICES);

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Tabs 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Tabs 在同一区域切换相关内容，当前选中项由外部状态控制。顶部选项实时切换样式与标签数量。"),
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

crate::component_test!("tabs");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "tabs",
            &[("tabs-underline", true)],
            &[("tabs-count", &["3", "4", "5"], 0)],
            cx,
        )
        .await;
    }
}
