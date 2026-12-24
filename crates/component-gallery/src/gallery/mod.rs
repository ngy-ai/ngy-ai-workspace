//! 组件示例页：组件目录（分类筛选 + 卡片）与页内示例详情。
//!
//! 合并进 `ngy-ai-workspace` 后不再维护自己的主题开关：外观统一跟随工作台的
//! 全局主题，示例默认在页面内展示并保留已调整的选项状态；示例标题栏右侧的
//! 「在新窗口打开」按钮可以把当前示例单独放到独立窗口里查看。

mod render;

use crate::catalog::{CATEGORIES, ComponentInfo};
use crate::example::ComponentExample;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

pub struct ComponentGallery {
    active_category: usize,
    active_component: Option<ComponentInfo>,
    /// 打开过的示例实体；切回目录再进入时保留已调整的配置项。
    examples: Vec<(&'static str, Entity<ComponentExample>)>,
}

impl ComponentGallery {
    pub fn new(cx: &mut Context<Self>) -> Self {
        // 工作台切换主题时，示例页里的示例与目录都要跟着重绘。
        cx.observe_global::<gpui_kit::base::Theme>(|_, cx| cx.notify())
            .detach();
        Self {
            active_category: 0,
            active_component: None,
            examples: Vec::new(),
        }
    }

    fn open_example(
        &mut self,
        component: ComponentInfo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.examples.iter().any(|(id, _)| *id == component.id) {
            let example = cx.new(|cx| ComponentExample::new(component, window, cx));
            self.examples.push((component.id, example));
            println!("[gallery] 打开组件示例：{}", component.title);
        }
        self.active_component = Some(component);
        cx.notify();
    }

    fn back_home(&mut self, cx: &mut Context<Self>) {
        if self.active_component.take().is_some() {
            cx.notify();
        }
    }

    fn select_category(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.active_category != index {
            self.active_category = index;
            cx.notify();
        }
    }

    fn visible_categories(&self) -> Vec<&'static str> {
        if self.active_category == 0 {
            CATEGORIES[1..].to_vec()
        } else {
            vec![CATEGORIES[self.active_category]]
        }
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w_full()
            .px_8()
            .pt_7()
            .pb_5()
            .bg(cx.theme().background)
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .id("gallery-mark")
                            .size_11()
                            .rounded_lg()
                            .bg(cx.theme().primary)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::new(IconName::Boxes)
                                    .size_6()
                                    .text_color(cx.theme().primary_foreground),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap_0()
                            .child(div().text_lg().font_semibold().child("GPUI Kit 组件示例"))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("按分类浏览组件，点击卡片在当前页面查看示例"),
                            ),
                    ),
            )
            .child(
                h_flex().w_full().mt_6().gap_1().child(
                    gpui_kit::component::tab::TabBar::new("component-categories")
                        .underline()
                        .selected_index(self.active_category)
                        .on_click(cx.listener(|this, index, _, cx| {
                            this.select_category(*index, cx);
                        }))
                        .children(
                            CATEGORIES
                                .iter()
                                .map(|label| gpui_kit::component::tab::Tab::new().label(*label)),
                        ),
                ),
            )
    }

    fn render_example_view(
        &self,
        component: ComponentInfo,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let example = self
            .examples
            .iter()
            .find(|(id, _)| *id == component.id)
            .map(|(_, example)| example.clone());

        let header = h_flex()
            .w_full()
            .gap_2()
            .items_center()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().title_bar)
            .child(
                Button::new("gallery-back")
                    .ghost()
                    .small()
                    .icon(IconName::ArrowLeft)
                    .label("组件列表")
                    .on_click(cx.listener(|this, _, _, cx| this.back_home(cx))),
            )
            .child(div().w(px(1.)).h_4().flex_shrink_0().bg(cx.theme().border))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(component.icon).size_4())
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .flex_shrink_0()
                            .child(format!("{} 示例", component.title)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(component.description),
                    ),
            )
            .child(
                Button::new("gallery-open-window")
                    .ghost()
                    .small()
                    .icon(IconName::ExternalLink)
                    .tooltip("在新窗口打开")
                    .on_click(move |_, _, cx| {
                        open_example_window(component, cx);
                    }),
            );

        let body = match example {
            Some(example) => div()
                .id("gallery-example")
                .test_support()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .child(example)
                .into_any_element(),
            None => div()
                .id("gallery-example")
                .test_support()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .p_8()
                .child(format!("{} 示例尚未准备好。", component.title))
                .into_any_element(),
        };

        v_flex()
            .id("component-gallery-root")
            .test_support()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(header)
            .child(body)
    }
}

impl Render for ComponentGallery {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(component) = self.active_component {
            return self.render_example_view(component, cx).into_any_element();
        }

        let visible_categories = self.visible_categories();
        let mut sections = v_flex().w_full().gap_8();
        for category in visible_categories {
            sections = sections.child(self.render_category(category, cx));
        }

        v_flex()
            .id("component-gallery-root")
            .test_support()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_header(cx))
            .child(
                div()
                    .id("gallery-home")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .size_full()
                            .overflow_y_scrollbar()
                            .px_8()
                            .pb_10()
                            .pt_6()
                            .bg(cx.theme().group_box)
                            .child(sections),
                    ),
            )
            .into_any_element()
    }
}

/// 在独立窗口中打开组件示例。新窗口使用独立的示例状态，不影响当前页面。
pub(crate) fn open_example_window(component: ComponentInfo, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(960.), px(720.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(720.), px(520.))),
        titlebar: Some(TitlebarOptions {
            title: Some(format!("{} 示例 — Ngy 工作台", component.title).into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| ComponentExample::new(component, window, cx))
    })
    .detach_and_log_err(cx);
    println!("[gallery] 在新窗口打开组件示例：{}", component.title);
}

#[cfg(test)]
mod tests {
    use super::ComponentGallery;
    use gpui_kit::test::{TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{
        AppContext, Bounds, MouseButton, TestAppContext, WindowBounds, WindowOptions, point, px,
        size,
    };

    fn click_label(window: &mut gpui_kit::Window, cx: &mut gpui_kit::App, label: &str) {
        let item = window.find_by_label(label);
        let bounds = item.bounds();
        let click = point(
            bounds.origin.x + bounds.size.width / 2.,
            bounds.origin.y + bounds.size.height / 2.,
        );
        window.pointer_down(click, MouseButton::Left, cx);
        window.pointer_up(click, MouseButton::Left, cx);
        window.render_frame(cx);
    }

    async fn open_gallery(
        cx: &mut TestAppContext,
    ) -> (
        gpui_kit::AnyWindowHandle,
        gpui_kit::Entity<ComponentGallery>,
    ) {
        cx.update(gpui_kit::init);
        let slot: std::rc::Rc<std::cell::RefCell<Option<gpui_kit::Entity<ComponentGallery>>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot_for_window = slot.clone();
        let (handle, _) = cx
            .update(|cx| {
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(1180.), px(820.)),
                        ))),
                        ..Default::default()
                    },
                    cx,
                    move |_, cx| {
                        let gallery = cx.new(ComponentGallery::new);
                        *slot_for_window.borrow_mut() = Some(gallery.clone());
                        gallery
                    },
                )
            })
            .await
            .unwrap();
        let gallery = slot.borrow().clone().expect("组件示例页已创建");
        (handle, gallery)
    }

    #[gpui_kit::test]
    async fn lists_components_and_filters_by_category(cx: &mut TestAppContext) {
        let (handle, _) = open_gallery(cx).await;

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find("gallery-home").visible(), "默认显示组件目录");
            assert!(
                window.find("component-card-button").visible(),
                "目录应包含 Button 组件卡片"
            );

            click_label(window, cx, "表单组件");
            assert!(
                window.find("component-card-checkbox").visible(),
                "表单组件分类应包含 Checkbox"
            );
            assert!(
                window.try_find("component-card-button").is_none(),
                "基础组件 Button 不应出现在表单组件分类"
            );

            click_label(window, cx, "全部");
            assert!(
                window.find("component-card-button").visible(),
                "切回全部分类后 Button 重新出现"
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    async fn opens_example_in_page_and_keeps_state(cx: &mut TestAppContext) {
        let (handle, _) = open_gallery(cx).await;

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("open-example-button", cx);
            window.render_frame(cx);
            assert!(
                window.find("gallery-example").visible(),
                "点击卡片后页内显示组件示例"
            );
            assert!(
                window.try_find("gallery-home").is_none(),
                "进入示例后目录不再显示"
            );

            window.click("button-loading", cx);
            assert_eq!(window.find("button-loading").checked(), Some(true));

            window.click("gallery-back", cx);
            window.render_frame(cx);
            assert!(window.find("gallery-home").visible(), "返回组件目录");

            window.click("open-example-button", cx);
            window.render_frame(cx);
            assert_eq!(
                window.find("button-loading").checked(),
                Some(true),
                "重新进入示例应保留已调整的选项状态"
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    async fn opens_example_in_a_new_window(cx: &mut TestAppContext) {
        let (handle, _) = open_gallery(cx).await;

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("open-example-button", cx);
            window.render_frame(cx);

            // 当前页面先改一个选项，用来确认新窗口使用独立的示例状态。
            window.click("button-loading", cx);
            assert_eq!(window.find("button-loading").checked(), Some(true));
            assert!(
                window.try_find("gallery-open-window").is_some(),
                "示例标题栏应提供在新窗口打开按钮"
            );
            window.click("gallery-open-window", cx);
        })
        .unwrap();

        cx.run_until_parked();
        let windows = cx.windows();
        assert_eq!(windows.len(), 2, "点击后应打开一个独立窗口");
        let example_window = windows
            .into_iter()
            .find(|window| *window != handle)
            .expect("找到新打开的组件示例窗口");

        cx.update_window(example_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("example-root").is_some(),
                "新窗口显示当前组件示例"
            );
            assert!(
                window.try_find("button-loading").is_some(),
                "新窗口渲染 Button 示例内容"
            );
            assert_ne!(
                window.find("button-loading").checked(),
                Some(true),
                "新窗口使用独立的示例状态，不跟随当前页面的选项"
            );
            assert!(
                window.try_find("gallery-back").is_none(),
                "独立窗口没有组件列表返回按钮"
            );
            assert!(
                window.try_find("gallery-open-window").is_none(),
                "独立窗口不再重复提供在新窗口打开"
            );
        })
        .unwrap();
    }
}
