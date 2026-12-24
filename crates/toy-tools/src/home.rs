//! 工具箱首页：按分类展示全部工具卡片。

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, button::Button, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::app::ToolboxState;
use crate::model::{Category, ToolId};
use crate::ui::{Chrome, hint, watch_theme};

pub(crate) struct HomeView {
    state: Entity<ToolboxState>,
    _subscriptions: Vec<Subscription>,
}

impl HomeView {
    pub(crate) fn new(state: Entity<ToolboxState>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&state, |_, _, cx| cx.notify());
        watch_theme(cx);
        Self {
            state,
            _subscriptions: vec![subscription],
        }
    }

    fn tool_card(&self, tool: ToolId, chrome: &Chrome) -> AnyElement {
        let state = self.state.clone();
        let icon_tile = div()
            .flex()
            .items_center()
            .justify_center()
            .size_10()
            .rounded(chrome.radius)
            .bg(chrome.muted)
            .text_color(chrome.foreground)
            .child(Icon::new(tool.icon()).size_5());
        let arrow = div()
            .text_color(chrome.muted_foreground)
            .child(Icon::new(IconName::ArrowRight).size_4());

        Button::new(SharedString::from(format!("tool-card-{}", tool.key())))
            .outline()
            .w_56()
            .h_auto()
            .p_4()
            .justify_start()
            .accessibility_label(tool.label())
            .child(
                v_flex()
                    .w_full()
                    .gap_3()
                    .items_start()
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .child(icon_tile)
                            .child(arrow),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .items_start()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(tool.label()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(chrome.muted_foreground)
                                    .whitespace_normal()
                                    .child(tool.description()),
                            ),
                    ),
            )
            .on_click(move |_, _, cx| {
                state.update(cx, |state, cx| state.open_tool(tool, cx));
            })
            .into_any_element()
    }

    fn render_section(
        &self,
        category: Category,
        tools: Vec<ToolId>,
        chrome: &Chrome,
    ) -> AnyElement {
        let header = h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(chrome.foreground)
                    .child(category.label()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(chrome.muted_foreground)
                    .child(format!("{} 个工具", tools.len())),
            );

        let grid = h_flex()
            .w_full()
            .flex_wrap()
            .gap_3()
            .items_start()
            .children(tools.into_iter().map(|tool| self.tool_card(tool, chrome)));

        v_flex()
            .w_full()
            .gap_3()
            .child(header)
            .child(grid)
            .into_any_element()
    }
}

impl Render for HomeView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = Chrome::of(cx);
        let selected = self.state.read(cx).category();

        let mut sections = Vec::new();
        for category in Category::SECTIONS {
            if selected != Category::All && selected != category {
                continue;
            }
            let tools: Vec<ToolId> = ToolId::ALL
                .into_iter()
                .filter(|tool| tool.category() == category)
                .collect();
            if !tools.is_empty() {
                sections.push(self.render_section(category, tools, &chrome));
            }
        }

        let empty = sections.is_empty().then(|| {
            v_flex()
                .w_full()
                .items_center()
                .gap_2()
                .p_8()
                .rounded(chrome.radius_lg)
                .border_1()
                .border_color(chrome.border)
                .bg(chrome.secondary)
                .child(
                    div()
                        .text_color(chrome.muted_foreground)
                        .child(Icon::new(IconName::Wrench).size_6()),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("这个分类还没有工具"),
                )
                .child(hint(&chrome, "切换到「全部」查看现有工具。"))
        });

        v_flex()
            .id("toolbox-home")
            .test_support()
            .w_full()
            .p_4()
            .gap_6()
            .child(hint(
                &chrome,
                "开发者常用小工具，即开即用；所有转换都在本机完成。",
            ))
            .children(sections)
            .children(empty)
    }
}
