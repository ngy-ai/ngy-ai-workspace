//! Base64 / Hex 编解码。默认保持旧版的实时编码，另提供解码模式。

use gpui_kit::component::{
    h_flex,
    input::{Editor, EditorState, InputEvent},
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::convert::encoding::{base64_decode, base64_encode, hex_decode, hex_encode};
use crate::ui::{Chrome, card, clear_button, copy_button, pane_title, toggle_button, watch_theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EncodingKind {
    Base64,
    Hex,
}

impl EncodingKind {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Base64 => "base64",
            Self::Hex => "hex",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Base64 => "Base64",
            Self::Hex => "十六进制",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Encode,
    Decode,
}

pub(crate) struct EncodingView {
    kind: EncodingKind,
    mode: Mode,
    input: Entity<EditorState>,
    result: Entity<EditorState>,
    result_is_error: bool,
    _subscriptions: Vec<Subscription>,
}

impl EncodingView {
    pub(crate) fn new(kind: EncodingKind, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            EditorState::new(window, cx).placeholder("输入要编码或解码的文本（支持多行）")
        });
        let result = cx.new(|cx| EditorState::new(window, cx).placeholder("结果将显示在这里"));
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.recompute(window, cx);
                }
            });
        watch_theme(cx);

        Self {
            kind,
            mode: Mode::Encode,
            input,
            result,
            result_is_error: false,
            _subscriptions: vec![subscription],
        }
    }

    fn recompute(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx).value().to_string();
        let outcome = if input.is_empty() {
            Ok(String::new())
        } else {
            match (self.mode, self.kind) {
                (Mode::Encode, EncodingKind::Base64) => Ok(base64_encode(&input)),
                (Mode::Encode, EncodingKind::Hex) => Ok(hex_encode(&input)),
                (Mode::Decode, EncodingKind::Base64) => base64_decode(&input),
                (Mode::Decode, EncodingKind::Hex) => hex_decode(&input),
            }
        };

        match outcome {
            Ok(text) => {
                self.result_is_error = false;
                self.result
                    .update(cx, |state, cx| state.set_value(text, window, cx));
            }
            Err(error) => {
                self.result_is_error = true;
                self.result.update(cx, |state, cx| {
                    state.set_value(format!("解码失败：{error}"), window, cx)
                });
            }
        }
        cx.notify();
    }

    fn set_mode(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != mode {
            self.mode = mode;
            self.recompute(window, cx);
        }
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.result_is_error = false;
        self.input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.result
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }
}

impl Render for EncodingView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = Chrome::of(cx);
        let input_empty = self.input.read(cx).value().is_empty();
        let result_empty = self.result.read(cx).value().is_empty();
        let encoding = self.mode == Mode::Encode;

        let mode_controls = h_flex()
            .gap_1()
            .items_center()
            .child(toggle_button(
                SharedString::from(format!("{}-mode-encode", self.kind.id())),
                "编码",
                encoding,
                cx.listener(|this, _, window, cx| this.set_mode(Mode::Encode, window, cx)),
            ))
            .child(toggle_button(
                SharedString::from(format!("{}-mode-decode", self.kind.id())),
                "解码",
                !encoding,
                cx.listener(|this, _, window, cx| this.set_mode(Mode::Decode, window, cx)),
            ));

        let left = card(&chrome)
            .flex_1()
            .min_w_0()
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(pane_title(
                        &chrome,
                        if encoding {
                            "原始文本"
                        } else {
                            "待解码文本"
                        },
                    ))
                    .child(mode_controls),
            )
            .child(Editor::new(&self.input).aria_label("输入文本").h(px(280.)));

        let result_title = format!(
            "{} {}（只读）",
            self.kind.label(),
            if encoding { "编码" } else { "解码" }
        );
        let status = if self.result_is_error {
            Some(div().text_xs().text_color(chrome.danger).child("解码失败"))
        } else if !result_empty {
            Some(
                div()
                    .text_xs()
                    .text_color(chrome.muted_foreground)
                    .child("正常"),
            )
        } else {
            None
        };
        let right = card(&chrome)
            .flex_1()
            .min_w_0()
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(pane_title(&chrome, &result_title))
                    .children(status),
            )
            .child(
                Editor::new(&self.result)
                    .aria_label(result_title)
                    .readonly(true)
                    .h(px(280.)),
            );

        let copy = copy_button(
            SharedString::from(format!("{}-copy-result", self.kind.id())),
            result_empty || self.result_is_error,
            cx.listener(|this, _, _, cx| {
                if this.result_is_error {
                    return;
                }
                let text = this.result.read(cx).value().to_string();
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }),
        );
        let clear = clear_button(
            SharedString::from(format!("{}-clear", self.kind.id())),
            input_empty && result_empty,
            cx.listener(|this, _, window, cx| this.clear(window, cx)),
        );

        v_flex()
            .id(SharedString::from(format!(
                "toolbox-{}-page",
                self.kind.id()
            )))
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

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use gpui_kit::TestAppContext;
    use gpui_kit::component::Root;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Harness {
        root: Entity<Root>,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.root.clone()
        }
    }

    #[gpui_kit::test]
    fn base64_switches_between_encode_and_decode(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let slot = Rc::new(RefCell::new(None));
        let slot_for_window = slot.clone();
        let handle = cx.add_window(move |window, cx| {
            let view = cx.new(|cx| EncodingView::new(EncodingKind::Base64, window, cx));
            *slot_for_window.borrow_mut() = Some(view.clone());
            let root = cx.new(|cx| Root::new(view, window, cx));
            Harness { root }
        });

        cx.update_window(handle.into(), |_, window, cx| {
            let view = slot.borrow().clone().expect("编码视图已创建");
            view.update(cx, |view, cx| {
                view.input
                    .update(cx, |state, cx| state.set_value("hello", window, cx));
                view.recompute(window, cx);
            });
            assert_eq!(view.read(cx).result.read(cx).value().as_ref(), "aGVsbG8=");

            view.update(cx, |view, cx| {
                view.input
                    .update(cx, |state, cx| state.set_value("aGVsbG8=", window, cx));
                view.set_mode(Mode::Decode, window, cx);
            });
            assert_eq!(view.read(cx).result.read(cx).value().as_ref(), "hello");
            assert!(!view.read(cx).result_is_error);

            view.update(cx, |view, cx| {
                view.input
                    .update(cx, |state, cx| state.set_value("%%%", window, cx));
                view.recompute(window, cx);
            });
            assert!(view.read(cx).result_is_error);
        })
        .unwrap();
    }
}
