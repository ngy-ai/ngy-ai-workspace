//! UUID v4 生成。

use gpui_kit::assets::IconName;
use gpui_kit::component::{Sizable as _, button::Button, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::convert::encoding::uuid_v4;
use crate::ui::{Chrome, card, hint, pane_title, watch_theme};

pub(crate) struct UuidView {
    value: String,
}

impl UuidView {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        watch_theme(cx);
        Self { value: uuid_v4() }
    }

    fn regenerate(&mut self, cx: &mut Context<Self>) {
        self.value = uuid_v4();
        cx.notify();
    }
}

impl Render for UuidView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = Chrome::of(cx);

        let regenerate = Button::new("uuid-regenerate")
            .outline()
            .small()
            .icon(IconName::RefreshCw)
            .label("重新生成")
            .on_click(cx.listener(|this, _, _, cx| this.regenerate(cx)));
        let copy = Button::new("uuid-copy")
            .outline()
            .small()
            .icon(IconName::Copy)
            .label("复制")
            .on_click(cx.listener(|this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(this.value.clone()));
            }));

        let panel = card(&chrome)
            .w_full()
            .child(pane_title(&chrome, "当前 UUID v4"))
            .child(
                div()
                    .w_full()
                    .p_3()
                    .rounded(chrome.radius)
                    .border_1()
                    .border_color(chrome.border)
                    .bg(chrome.background)
                    .font_family(chrome.mono_font.clone())
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.value.clone()),
            )
            .child(hint(&chrome, "每次生成一个新的随机 UUID v4。"))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(regenerate)
                    .child(copy),
            );

        v_flex()
            .id("toolbox-uuid-page")
            .test_support()
            .w_full()
            .p_4()
            .child(panel)
    }
}
