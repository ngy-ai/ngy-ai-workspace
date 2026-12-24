//! Unicode 转义转换：中文 ↔ `\uXXXX`。

use gpui_kit::component::{
    Sizable as _,
    button::Button,
    h_flex,
    input::{Editor, EditorState, InputEvent},
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::convert::json::{from_unicode_escape, to_unicode_escape};
use crate::ui::{Chrome, card, clear_button, copy_button, pane_title, watch_theme};

pub(crate) struct UnicodeView {
    input: Entity<EditorState>,
    result: Entity<EditorState>,
    _subscriptions: Vec<Subscription>,
}

impl UnicodeView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input =
            cx.new(|cx| EditorState::new(window, cx).placeholder("粘贴或输入文本，支持多行"));
        let result = cx.new(|cx| EditorState::new(window, cx).placeholder("结果将显示在这里"));
        let subscription = cx.subscribe_in(&input, window, |_, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        watch_theme(cx);

        Self {
            input,
            result,
            _subscriptions: vec![subscription],
        }
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>, f: fn(&str) -> String) {
        let input = self.input.read(cx).value().trim().to_string();
        let output = if input.is_empty() {
            String::new()
        } else {
            f(&input)
        };
        self.result
            .update(cx, |state, cx| state.set_value(output, window, cx));
        cx.notify();
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.result
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }
}

impl Render for UnicodeView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = Chrome::of(cx);
        let input_empty = self.input.read(cx).value().is_empty();
        let result_empty = self.result.read(cx).value().is_empty();

        let clear = clear_button(
            "unicode-clear",
            input_empty && result_empty,
            cx.listener(|this, _, window, cx| this.clear(window, cx)),
        );
        let copy = copy_button(
            "unicode-copy",
            result_empty,
            cx.listener(|this, _, _, cx| {
                let text = this.result.read(cx).value().to_string();
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }),
        );

        let status = (!result_empty).then(|| {
            div()
                .text_xs()
                .text_color(chrome.muted_foreground)
                .child("正常")
        });
        let left = card(&chrome)
            .flex_1()
            .min_w_0()
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(pane_title(&chrome, "原始文本（支持多行）"))
                    .child(clear),
            )
            .child(Editor::new(&self.input).aria_label("原始文本").h(px(360.)));
        let right = card(&chrome)
            .flex_1()
            .min_w_0()
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(pane_title(&chrome, "结果（只读）"))
                            .children(status),
                    )
                    .child(copy),
            )
            .child(
                Editor::new(&self.result)
                    .aria_label("Unicode 结果")
                    .readonly(true)
                    .h(px(360.)),
            );

        let operations =
            h_flex()
                .w_full()
                .gap_2()
                .flex_wrap()
                .items_center()
                .child(
                    Button::new("unicode-op-to")
                        .outline()
                        .small()
                        .label("中文转Unicode")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.apply(window, cx, to_unicode_escape)
                        })),
                )
                .child(
                    Button::new("unicode-op-from")
                        .outline()
                        .small()
                        .label("Unicode转中文")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.apply(window, cx, from_unicode_escape)
                        })),
                );

        v_flex()
            .id("toolbox-unicode-page")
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
            .child(operations)
    }
}
