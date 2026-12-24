mod options;

use crate::catalog::ComponentInfo;
use crate::components;
use gpui_kit::component::{
    ActiveTheme as _, Icon, StyledExt as _,
    color_picker::ColorPickerState,
    input::InputState,
    scroll::ScrollableElement as _,
    select::{SelectEvent, SelectState},
    v_flex,
};
use gpui_kit::*;
use options::OptionsState;

pub(crate) struct ComponentExample {
    pub(crate) component: ComponentInfo,
    pub(crate) checkbox: bool,
    pub(crate) switch: bool,
    pub(crate) input: Entity<InputState>,
    pub(crate) select: Entity<SelectState<Vec<&'static str>>>,
    pub(crate) active_tab: usize,
    pub(crate) last_action: Option<String>,
    pub(crate) accordion_open: Vec<usize>,
    pub(crate) nested_accordion_open: Vec<usize>,
    pub(crate) accordion_multiple: bool,
    pub(crate) accordion_bordered: bool,
    pub(crate) accordion_disabled: bool,
    pub(crate) accordion_size: Entity<SelectState<Vec<&'static str>>>,
    pub(crate) alert_dialog_overlay_closable: bool,
    pub(crate) alert_dialog_close_button: bool,
    pub(crate) alert_dialog_keyboard: bool,
    pub(crate) alert_dialog_show_icon: bool,
    pub(crate) alert_dialog_centered: bool,
    pub(crate) alert_dialog_show_cancel: bool,
    pub(crate) alert_dialog_danger: bool,
    pub(crate) alert_dialog_entrance: Entity<SelectState<Vec<&'static str>>>,
    pub(crate) alert_dialog_width: Entity<SelectState<Vec<&'static str>>>,
    pub(crate) options: OptionsState,
    pub(crate) color_picker_state: Option<Entity<ColorPickerState>>,
}

impl ComponentExample {
    pub(crate) fn new(
        component: ComponentInfo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // 合并进工作台后示例嵌入页面，主题切换由工作台统一触发，这里跟着重绘。
        cx.observe_global::<gpui_kit::base::Theme>(|_, cx| cx.notify())
            .detach();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("输入一些文字..."));
        let color_picker_state = if component.id == "color-picker" {
            let state =
                cx.new(|cx| ColorPickerState::new(window, cx).default_value(cx.theme().primary));
            cx.observe(&state, |_, _, cx| cx.notify()).detach();
            println!("[color-picker] 创建状态");
            Some(state)
        } else {
            None
        };
        let select = cx.new(|cx| {
            SelectState::new(
                vec!["Apple", "Orange", "Banana"],
                Some(gpui_kit::base::IndexPath::default()),
                window,
                cx,
            )
        });
        let accordion_size = cx.new(|cx| {
            SelectState::new(
                vec!["XSmall", "Small", "Medium", "Large"],
                Some(gpui_kit::base::IndexPath::new(2)),
                window,
                cx,
            )
        });
        cx.subscribe(
            &accordion_size,
            |this, _, event: &SelectEvent<Vec<&'static str>>, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.last_action = Some(format!("尺寸：{value}"));
                    cx.notify();
                }
            },
        )
        .detach();
        let alert_dialog_entrance = cx.new(|cx| {
            SelectState::new(
                vec!["SlideDown", "Fade", "FadeSlide", "None"],
                Some(gpui_kit::base::IndexPath::default()),
                window,
                cx,
            )
        });
        let alert_dialog_width = cx.new(|cx| {
            SelectState::new(
                vec!["448", "560", "640"],
                Some(gpui_kit::base::IndexPath::default()),
                window,
                cx,
            )
        });
        cx.subscribe(
            &alert_dialog_entrance,
            |this, _, event: &SelectEvent<Vec<&'static str>>, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.last_action = Some(format!("入场动画：{value}"));
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe(
            &alert_dialog_width,
            |this, _, event: &SelectEvent<Vec<&'static str>>, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.last_action = Some(format!("宽度：{value}"));
                    cx.notify();
                }
            },
        )
        .detach();
        Self {
            component,
            checkbox: false,
            switch: false,
            input,
            select,
            active_tab: 0,
            last_action: None,
            accordion_open: vec![0],
            nested_accordion_open: Vec::new(),
            accordion_multiple: true,
            accordion_bordered: true,
            accordion_disabled: false,
            accordion_size,
            alert_dialog_overlay_closable: false,
            alert_dialog_close_button: false,
            alert_dialog_keyboard: true,
            alert_dialog_show_icon: false,
            alert_dialog_centered: false,
            alert_dialog_show_cancel: true,
            alert_dialog_danger: false,
            alert_dialog_entrance,
            alert_dialog_width,
            options: OptionsState::default(),
            color_picker_state,
        }
    }

    fn render_example(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        components::render(self, window, cx)
    }

    #[allow(dead_code)]
    pub(crate) fn demo_section(
        &self,
        cx: &mut Context<Self>,
        title: &'static str,
        desc: &'static str,
        content: impl IntoElement,
        tip: impl IntoElement,
    ) -> impl IntoElement {
        v_flex()
            .w_full()
            .gap_6()
            .child(
                v_flex()
                    .gap_1()
                    .child(div().text_xl().font_semibold().child(title))
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(desc),
                    ),
            )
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

    pub(crate) fn render_placeholder(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = format!("{} 示例", self.component.title);
        let description = format!(
            "当前页面展示 {} 的示例。完整示例将按组件逐步补充。",
            self.component.title
        );

        v_flex()
            .w_full()
            .gap_5()
            .child(
                v_flex()
                    .gap_1()
                    .child(div().text_xl().font_semibold().child(title))
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(description),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .p_8()
                    .rounded_xl()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .child(
                        v_flex()
                            .items_center()
                            .gap_3()
                            .child(
                                Icon::new(self.component.icon)
                                    .size_10()
                                    .text_color(cx.theme().primary),
                            )
                            .child(div().text_base().child(self.component.description)),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("每个组件示例都保留在组件示例页内。"),
            )
    }
}

impl Render for ComponentExample {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("example-root")
            .test_support()
            .size_full()
            .min_h_0()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_scrollbar()
                    .p_8()
                    .child(self.render_example(window, cx)),
            )
    }
}
