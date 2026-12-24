//! 组件示例的通用顶部配置项。
//!
//! 组件只需声明布尔开关与枚举切换，状态统一存放在 [`OptionsState`]，
//! 面板样式、调试信息与交互校验由公共实现提供。

use std::collections::HashMap;

use crate::example::ComponentExample;
use gpui_kit::component::{
    ActiveTheme as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    h_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// `(id, label, 默认值)`
pub(crate) type FlagSpec = (&'static str, &'static str, bool);
/// `(id, label, 可选值, 默认下标)`
pub(crate) type ChoiceSpec = (&'static str, &'static str, &'static [&'static str], usize);

#[derive(Default)]
pub(crate) struct OptionsState {
    flags: HashMap<&'static str, bool>,
    choices: HashMap<&'static str, usize>,
}

impl OptionsState {
    pub(crate) fn flag(&self, id: &'static str, default: bool) -> bool {
        self.flags.get(id).copied().unwrap_or(default)
    }

    pub(crate) fn choice(&self, id: &'static str, default: usize) -> usize {
        self.choices.get(id).copied().unwrap_or(default)
    }

    pub(crate) fn set_flag(&mut self, id: &'static str, value: bool) {
        self.flags.insert(id, value);
    }

    pub(crate) fn set_choice(&mut self, id: &'static str, value: usize) {
        self.choices.insert(id, value);
    }
}

impl ComponentExample {
    pub(crate) fn options_panel(
        &self,
        cx: &mut Context<Self>,
        flags: &'static [FlagSpec],
        choices: &'static [ChoiceSpec],
    ) -> AnyElement {
        let mut row = h_flex().w_full().flex_wrap().items_center().gap_4();

        for &(id, label, default) in flags {
            row = row.child(
                Checkbox::new(id)
                    .label(label)
                    .checked(self.options.flag(id, default))
                    .on_change(cx.listener(move |this, checked, _, cx| {
                        this.options.set_flag(id, *checked);
                        this.last_action =
                            Some(format!("{id}：{}", if *checked { "开启" } else { "关闭" }));
                        cx.notify();
                    })),
            );
        }

        for &(id, label, values, default) in choices {
            let selected = self.options.choice(id, default);
            let mut group = h_flex()
                .items_center()
                .gap_1()
                .child(div().text_sm().child(label));
            for (index, value) in values.iter().enumerate() {
                let value = *value;
                let button = Button::new(SharedString::from(format!("{id}-{index}")))
                    .label(value)
                    .when(index == selected, |button| button.primary())
                    .when(index != selected, |button| button.ghost())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.options.set_choice(id, index);
                        this.last_action = Some(format!("{label}：{value}"));
                        cx.notify();
                    }));
                group = group.child(button);
            }
            row = row.child(group);
        }

        div()
            .w_full()
            .p_4()
            .rounded_xl()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().group_box)
            .child(
                row.child(
                    div()
                        .ml_auto()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "事件：{}",
                            self.last_action.as_deref().unwrap_or("无")
                        )),
                ),
            )
            .into_any_element()
    }
}
