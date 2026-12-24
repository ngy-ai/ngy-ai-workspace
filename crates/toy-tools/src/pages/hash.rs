//! 摘要与校验工具页：MD5 / SHA1 / SHA256 / SHA512 / CRC32。

use gpui_kit::component::{
    h_flex,
    input::{Editor, EditorState, InputEvent},
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::convert::digest::{crc32_hex, md5_hex, sha1_hex, sha256_hex, sha512_hex};
use crate::ui::{Chrome, card, clear_button, copy_button, pane_title, watch_theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HashKind {
    Md5,
    Sha1,
    Sha256,
    Sha512,
    Crc32,
}

impl HashKind {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Md5 => "md5",
            Self::Sha1 => "sha1",
            Self::Sha256 => "sha256",
            Self::Sha512 => "sha512",
            Self::Crc32 => "crc32",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Md5 => "MD5",
            Self::Sha1 => "SHA1",
            Self::Sha256 => "SHA256",
            Self::Sha512 => "SHA512",
            Self::Crc32 => "CRC32",
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            Self::Md5 => "输入要计算 MD5 的文本（支持多行）",
            Self::Sha1 => "输入要计算 SHA1 的文本（支持多行）",
            Self::Sha256 => "输入要计算 SHA256 的文本（支持多行）",
            Self::Sha512 => "输入要计算 SHA512 的文本（支持多行）",
            Self::Crc32 => "输入要计算 CRC32 的文本（支持多行）",
        }
    }

    fn compute(self, input: &str) -> String {
        match self {
            Self::Md5 => md5_hex(input),
            Self::Sha1 => sha1_hex(input),
            Self::Sha256 => sha256_hex(input),
            Self::Sha512 => sha512_hex(input),
            Self::Crc32 => crc32_hex(input),
        }
    }
}

pub(crate) struct HashView {
    kind: HashKind,
    input: Entity<EditorState>,
    result: Entity<EditorState>,
    _subscriptions: Vec<Subscription>,
}

impl HashView {
    pub(crate) fn new(kind: HashKind, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| EditorState::new(window, cx).placeholder(kind.placeholder()));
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
            input,
            result,
            _subscriptions: vec![subscription],
        }
    }

    fn recompute(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx).value().to_string();
        let output = if input.is_empty() {
            String::new()
        } else {
            self.kind.compute(&input)
        };
        self.result
            .update(cx, |state, cx| state.set_value(output, window, cx));
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.result
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }
}

impl Render for HashView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = Chrome::of(cx);
        let input_value = self.input.read(cx).value();
        let result_value = self.result.read(cx).value();
        let result_title = format!("{} 结果（只读）", self.kind.label());

        let copy = copy_button(
            SharedString::from(format!("{}-copy-result", self.kind.id())),
            result_value.is_empty(),
            cx.listener(|this, _, _, cx| {
                let text = this.result.read(cx).value().to_string();
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }),
        );
        let clear = clear_button(
            SharedString::from(format!("{}-clear", self.kind.id())),
            input_value.is_empty() && result_value.is_empty(),
            cx.listener(|this, _, window, cx| this.clear(window, cx)),
        );

        let left = card(&chrome)
            .flex_1()
            .min_w_0()
            .child(pane_title(&chrome, "输入文本"))
            .child(Editor::new(&self.input).aria_label("输入文本").h(px(240.)));
        let right = card(&chrome)
            .flex_1()
            .min_w_0()
            .child(pane_title(&chrome, &result_title))
            .child(
                Editor::new(&self.result)
                    .aria_label(result_title)
                    .readonly(true)
                    .h(px(240.)),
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
