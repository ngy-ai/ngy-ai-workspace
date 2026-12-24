//! 时间戳转换：Unix 时间戳 ↔ 日期时间。

use gpui_kit::component::{
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::convert::timestamp::{date_to_timestamp, timestamp_to_local};
use crate::ui::{
    Chrome, card, copy_button, hint, pane_title, result_row, toggle_button, watch_theme,
};

pub(crate) struct TimestampView {
    ts_input: Entity<InputState>,
    date_input: Entity<InputState>,
    /// 默认按毫秒解释输入，与旧版工具一致。
    unit_ms: bool,
    _subscriptions: Vec<Subscription>,
}

impl TimestampView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let ts_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("输入时间戳，如 1700000000000"));
        let date_input = cx
            .new(|cx| InputState::new(window, cx).placeholder("输入日期，如 2023-11-15 00:00:00"));

        let mut subscriptions = Vec::new();
        for input in [&ts_input, &date_input] {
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
            ts_input,
            date_input,
            unit_ms: true,
            _subscriptions: subscriptions,
        }
    }

    fn ts_result(&self, cx: &App) -> Option<String> {
        let raw = self.ts_input.read(cx).value();
        let value = raw.trim().parse::<i64>().ok()?;
        timestamp_to_local(value, self.unit_ms)
    }

    fn date_result(&self, cx: &App) -> Option<String> {
        let raw = self.date_input.read(cx).value();
        date_to_timestamp(raw.as_ref()).map(|value| value.to_string())
    }

    fn set_unit(&mut self, unit_ms: bool, cx: &mut Context<Self>) {
        if self.unit_ms != unit_ms {
            self.unit_ms = unit_ms;
            cx.notify();
        }
    }
}

impl Render for TimestampView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = Chrome::of(cx);
        let ts_result = self.ts_result(cx);
        let date_result = self.date_result(cx);

        let unit_controls = h_flex()
            .gap_1()
            .items_center()
            .child(hint(&chrome, "单位"))
            .child(toggle_button(
                "timestamp-unit-sec",
                "秒",
                !self.unit_ms,
                cx.listener(|this, _, _, cx| this.set_unit(false, cx)),
            ))
            .child(toggle_button(
                "timestamp-unit-ms",
                "毫秒",
                self.unit_ms,
                cx.listener(|this, _, _, cx| this.set_unit(true, cx)),
            ));

        let ts_copy = copy_button(
            "timestamp-copy-ts",
            ts_result.is_none(),
            cx.listener(|this, _, _, cx| {
                if let Some(text) = this.ts_result(cx) {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }),
        );
        let to_date = card(&chrome)
            .w_full()
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(pane_title(&chrome, "时间戳 → 日期"))
                    .child(unit_controls),
            )
            .child(Input::new(&self.ts_input).aria_label("Unix 时间戳"))
            .child(result_row(
                &chrome,
                "本地时间",
                ts_result.clone(),
                "输入 Unix 时间戳后显示本地日期时间",
                false,
                ts_copy,
            ));

        let date_copy = copy_button(
            "timestamp-copy-date",
            date_result.is_none(),
            cx.listener(|this, _, _, cx| {
                if let Some(text) = this.date_result(cx) {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }),
        );
        let to_timestamp = card(&chrome)
            .w_full()
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(pane_title(&chrome, "日期 → 时间戳"))
                    .child(hint(&chrome, "按 UTC 解析")),
            )
            .child(Input::new(&self.date_input).aria_label("日期时间"))
            .child(result_row(
                &chrome,
                "Unix 秒",
                date_result.clone(),
                "格式：YYYY-MM-DD HH:MM:SS",
                false,
                date_copy,
            ));

        v_flex()
            .id("toolbox-timestamp-page")
            .test_support()
            .w_full()
            .p_4()
            .gap_4()
            .child(to_date)
            .child(to_timestamp)
    }
}
