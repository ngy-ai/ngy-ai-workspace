//! JSON 格式化与文本转义工具页。

use gpui_kit::component::{
    Sizable as _,
    button::Button,
    h_flex,
    input::{Editor, EditorState, InputEvent},
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::convert::json::{
    add_escape, compact_json, escaped_newline_to_raw, format_json, from_unicode_escape,
    raw_newline_to_escaped, remove_escape, to_unicode_escape,
};
use crate::ui::{Chrome, card, clear_button, copy_button, pane_title, watch_theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JsonOperation {
    Format,
    Compact,
    ToUnicode,
    FromUnicode,
    AddEscape,
    RemoveEscape,
    EscapedNewlineToRaw,
    RawNewlineToEscaped,
}

impl JsonOperation {
    const ALL: [(Self, &'static str, &'static str); 8] = [
        (Self::Format, "格式化", "json-op-format"),
        (Self::Compact, "压缩", "json-op-compact"),
        (Self::ToUnicode, "中文转Unicode", "json-op-to-unicode"),
        (Self::FromUnicode, "Unicode转中文", "json-op-from-unicode"),
        (Self::AddEscape, "添加转义", "json-op-escape"),
        (Self::RemoveEscape, "去除转义", "json-op-unescape"),
        (Self::EscapedNewlineToRaw, "\\n转行", "json-op-n-to-newline"),
        (Self::RawNewlineToEscaped, "行转\\n", "json-op-newline-to-n"),
    ];

    fn apply(self, input: &str) -> Result<String, String> {
        match self {
            Self::Format => format_json(input),
            Self::Compact => compact_json(input),
            Self::ToUnicode => Ok(to_unicode_escape(input)),
            Self::FromUnicode => Ok(from_unicode_escape(input)),
            Self::AddEscape => Ok(add_escape(input)),
            Self::RemoveEscape => Ok(remove_escape(input)),
            Self::EscapedNewlineToRaw => Ok(escaped_newline_to_raw(input)),
            Self::RawNewlineToEscaped => Ok(raw_newline_to_escaped(input)),
        }
    }
}

pub(crate) struct JsonView {
    input: Entity<EditorState>,
    result: Entity<EditorState>,
    /// 当前结果是否为 JSON 解析错误，用于结果区状态标签。
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl JsonView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("json")
                .placeholder("粘贴或输入 JSON，支持多行")
        });
        let result = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("json")
                .placeholder("结果将显示在这里")
        });
        let subscription = cx.subscribe_in(&input, window, |_, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                // 清空按钮的可用状态随输入变化。
                cx.notify();
            }
        });
        watch_theme(cx);

        Self {
            input,
            result,
            error: None,
            _subscriptions: vec![subscription],
        }
    }

    fn apply(&mut self, operation: JsonOperation, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx).value().trim().to_string();
        if input.is_empty() {
            self.error = None;
            self.result
                .update(cx, |state, cx| state.set_value("", window, cx));
        } else {
            match operation.apply(&input) {
                Ok(output) => {
                    self.error = None;
                    self.result
                        .update(cx, |state, cx| state.set_value(output, window, cx));
                }
                Err(error) => {
                    self.error = Some(error.clone());
                    self.result
                        .update(cx, |state, cx| state.set_value(error, window, cx));
                }
            }
        }
        cx.notify();
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.result
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }
}

impl Render for JsonView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = Chrome::of(cx);
        let input_empty = self.input.read(cx).value().is_empty();
        let result_empty = self.result.read(cx).value().is_empty();

        let status = match &self.error {
            Some(_) => Some(div().text_xs().text_color(chrome.danger).child("解析失败")),
            None if !result_empty => Some(
                div()
                    .text_xs()
                    .text_color(chrome.muted_foreground)
                    .child("正常"),
            ),
            None => None,
        };

        let clear = clear_button(
            "json-clear",
            input_empty && result_empty,
            cx.listener(|this, _, window, cx| this.clear(window, cx)),
        );
        let copy = copy_button(
            "json-copy",
            result_empty,
            cx.listener(|this, _, _, cx| {
                let text = this.result.read(cx).value().to_string();
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }),
        );

        let left = card(&chrome)
            .flex_1()
            .min_w_0()
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(pane_title(&chrome, "原始 JSON（支持多行）"))
                    .child(clear),
            )
            .child(Editor::new(&self.input).aria_label("原始 JSON").h(px(360.)));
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
                    .aria_label("JSON 结果")
                    .readonly(true)
                    .h(px(360.)),
            );

        let operations = h_flex()
            .w_full()
            .gap_2()
            .flex_wrap()
            .items_center()
            .children(
                JsonOperation::ALL
                    .into_iter()
                    .map(|(operation, label, id)| {
                        Button::new(id).outline().small().label(label).on_click(
                            cx.listener(move |this, _, window, cx| {
                                this.apply(operation, window, cx)
                            }),
                        )
                    }),
            );

        v_flex()
            .id("toolbox-json-page")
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

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use gpui_kit::TestAppContext;
    use gpui_kit::component::Root;
    use gpui_kit::test::TestWindowExt as _;

    struct Harness {
        root: Entity<Root>,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.root.clone()
        }
    }

    #[gpui_kit::test]
    fn formats_and_reports_invalid_json(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot_for_window = slot.clone();
        let handle = cx.add_window(move |window, cx| {
            let view = cx.new(|cx| JsonView::new(window, cx));
            *slot_for_window.borrow_mut() = Some(view.clone());
            let root = cx.new(|cx| Root::new(view, window, cx));
            Harness { root }
        });

        cx.update_window(handle.into(), |_, window, cx| {
            let view = slot.borrow().clone().expect("JSON 视图已创建");
            view.update(cx, |view, cx| {
                view.input
                    .update(cx, |state, cx| state.set_value("{\"a\":1}", window, cx));
                view.apply(JsonOperation::Format, window, cx);
            });
            assert_eq!(
                view.read(cx).result.read(cx).value().as_ref(),
                "{\n  \"a\": 1\n}"
            );
            assert!(view.read(cx).error.is_none());

            view.update(cx, |view, cx| {
                view.input
                    .update(cx, |state, cx| state.set_value("{oops}", window, cx));
                view.apply(JsonOperation::Format, window, cx);
            });
            assert!(view.read(cx).error.is_some());
            window.render_frame(cx);
            assert!(window.try_find("toolbox-json-page").is_some());
        })
        .unwrap();
    }
}
