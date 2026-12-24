//! URL 百分号编码与解码。

use gpui_kit::component::{
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::convert::encoding::{url_decode, url_encode};
use crate::ui::{Chrome, card, copy_button, pane_title, result_row, watch_theme};

pub(crate) struct UrlView {
    encode_input: Entity<InputState>,
    decode_input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl UrlView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let encode_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("输入要编码的文本，如 a b/c?x=1"));
        let decode_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("输入要解码的文本，如 a%20b%2Fc"));

        let mut subscriptions = Vec::new();
        for input in [&encode_input, &decode_input] {
            subscriptions.push(cx.subscribe_in(
                input,
                window,
                |_, _, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                },
            ));
        }
        watch_theme(cx);

        Self {
            encode_input,
            decode_input,
            _subscriptions: subscriptions,
        }
    }

    fn encoded(&self, cx: &App) -> Option<String> {
        let raw = self.encode_input.read(cx).value();
        let input = raw.trim();
        (!input.is_empty()).then(|| url_encode(input))
    }

    fn decoded(&self, cx: &App) -> Result<Option<String>, String> {
        let raw = self.decode_input.read(cx).value();
        let input = raw.trim();
        if input.is_empty() {
            Ok(None)
        } else {
            url_decode(input).map(Some)
        }
    }
}

impl Render for UrlView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = Chrome::of(cx);
        let encoded = self.encoded(cx);
        let decoded = self.decoded(cx);
        let decoded_has_value = matches!(&decoded, Ok(Some(_)));
        let (decoded_text, decoded_error) = match decoded {
            Ok(value) => (value, false),
            Err(error) => (Some(error), true),
        };

        let encode_copy = copy_button(
            "url-encode-copy",
            encoded.is_none(),
            cx.listener(|this, _, _, cx| {
                if let Some(text) = this.encoded(cx) {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }),
        );
        let encode_card = card(&chrome)
            .w_full()
            .child(pane_title(&chrome, "文本 → 编码"))
            .child(Input::new(&self.encode_input).aria_label("待编码文本"))
            .child(result_row(
                &chrome,
                "结果",
                encoded,
                "输入文本后显示百分号编码",
                false,
                encode_copy,
            ));

        let decode_copy = copy_button(
            "url-decode-copy",
            !decoded_has_value,
            cx.listener(|this, _, _, cx| {
                if let Ok(Some(text)) = this.decoded(cx) {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }),
        );
        let decode_card = card(&chrome)
            .w_full()
            .child(pane_title(&chrome, "编码 → 文本"))
            .child(Input::new(&self.decode_input).aria_label("待解码文本"))
            .child(result_row(
                &chrome,
                "结果",
                decoded_text,
                "输入编码串后显示原始文本",
                decoded_error,
                decode_copy,
            ));

        v_flex()
            .id("toolbox-url-page")
            .test_support()
            .w_full()
            .p_4()
            .gap_4()
            .child(encode_card)
            .child(decode_card)
    }
}
