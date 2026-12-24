//! HMAC-SHA256：带密钥的消息摘要。

use gpui_kit::component::{
    h_flex,
    input::{Editor, EditorState, InputEvent},
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::convert::digest::hmac_sha256_hex;
use crate::ui::{Chrome, card, clear_button, copy_button, pane_title, watch_theme};

pub(crate) struct HmacView {
    key: Entity<EditorState>,
    message: Entity<EditorState>,
    result: Entity<EditorState>,
    _subscriptions: Vec<Subscription>,
}

impl HmacView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let key = cx.new(|cx| EditorState::new(window, cx).placeholder("密钥（任意字符串）"));
        let message = cx.new(|cx| EditorState::new(window, cx).placeholder("待签名的消息"));
        let result = cx.new(|cx| EditorState::new(window, cx).placeholder("结果将显示在这里"));

        let mut subscriptions = Vec::new();
        for input in [&key, &message] {
            subscriptions.push(cx.subscribe_in(
                input,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.recompute(window, cx);
                    }
                },
            ));
        }
        watch_theme(cx);

        Self {
            key,
            message,
            result,
            _subscriptions: subscriptions,
        }
    }

    fn recompute(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.key.read(cx).value().to_string();
        let message = self.message.read(cx).value().to_string();
        let output = hmac_sha256_hex(&key, &message);
        self.result
            .update(cx, |state, cx| state.set_value(output, window, cx));
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.key
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.message
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.result
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }
}

impl Render for HmacView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = Chrome::of(cx);
        let key_empty = self.key.read(cx).value().is_empty();
        let message_empty = self.message.read(cx).value().is_empty();
        let result_empty = self.result.read(cx).value().is_empty();

        let copy = copy_button(
            "hmac-copy-result",
            result_empty,
            cx.listener(|this, _, _, cx| {
                let text = this.result.read(cx).value().to_string();
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }),
        );
        let clear = clear_button(
            "hmac-clear",
            key_empty && message_empty && result_empty,
            cx.listener(|this, _, window, cx| this.clear(window, cx)),
        );

        let left = card(&chrome)
            .flex_1()
            .min_w_0()
            .child(pane_title(&chrome, "密钥"))
            .child(Editor::new(&self.key).aria_label("密钥").h(px(128.)))
            .child(pane_title(&chrome, "消息"))
            .child(Editor::new(&self.message).aria_label("消息").h(px(128.)));
        let right = card(&chrome)
            .flex_1()
            .min_w_0()
            .child(pane_title(&chrome, "HMAC 结果（只读）"))
            .child(
                Editor::new(&self.result)
                    .aria_label("HMAC 结果（只读）")
                    .readonly(true)
                    .h(px(298.)),
            );

        v_flex()
            .id("toolbox-hmac-page")
            .test_support()
            .w_full()
            .p_4()
            .gap_4()
            .child(
                h_flex()
                    .w_full()
                    .gap_4()
                    .items_start()
                    .child(left)
                    .child(right),
            )
            .child(h_flex().gap_2().items_center().child(copy).child(clear))
    }
}
