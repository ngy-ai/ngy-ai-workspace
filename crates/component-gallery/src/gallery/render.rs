use super::ComponentGallery;
use crate::catalog::{COMPONENTS, ComponentInfo};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::*;

impl ComponentGallery {
    pub(super) fn render_category(
        &self,
        category: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let cards: Vec<ComponentInfo> = COMPONENTS
            .iter()
            .copied()
            .filter(|component| component.category == category)
            .collect();

        v_flex()
            .w_full()
            .gap_4()
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(div().w_1().h_5().rounded_full().bg(cx.theme().primary))
                    .child(div().text_lg().font_semibold().child(category)),
            )
            .child({
                let mut cards_element = h_flex().w_full().flex_wrap().gap_4();
                for component in cards {
                    cards_element = cards_element.child(self.render_card(component, cx));
                }
                cards_element
            })
    }

    pub(super) fn render_card(
        &self,
        component: ComponentInfo,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let icon_bg = match component.category {
            "基础组件" => cx.theme().blue,
            "表单组件" => cx.theme().green,
            _ => cx.theme().accent,
        };

        v_flex()
            .id(format!("component-card-{}", component.id))
            .test_support()
            .w(px(260.))
            .flex_basis(px(260.))
            .flex_shrink(0.)
            .min_h_0()
            .p_5()
            .gap_3()
            .rounded_xl()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .hover(|style| style.border_color(cx.theme().primary))
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .justify_between()
                    .child(
                        div()
                            .size_10()
                            .rounded_lg()
                            .bg(icon_bg.opacity(0.12))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(component.icon).size_5().text_color(icon_bg)),
                    )
                    .child(
                        Icon::new(IconName::Star)
                            .size_4()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(div().text_base().font_semibold().child(component.title))
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(component.description),
                    ),
            )
            .child(div().flex_1())
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                Icon::new(IconName::Flame)
                                    .size_3()
                                    .text_color(cx.theme().primary),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("示例"),
                            ),
                    )
                    .child(
                        Button::new(format!("open-example-{}", component.id))
                            .primary()
                            .small()
                            .label("使用")
                            .icon(IconName::ArrowRight)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_example(component, window, cx);
                            })),
                    ),
            )
    }
}
