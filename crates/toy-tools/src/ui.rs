//! 工具箱共用的界面片段与主题令牌。

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

/// 从工作台全局主题取出的一组语义色与尺寸，避免各工具页重复写字段名。
#[derive(Clone)]
pub(crate) struct Chrome {
    pub background: Hsla,
    pub foreground: Hsla,
    pub muted_foreground: Hsla,
    pub secondary: Hsla,
    pub muted: Hsla,
    pub border: Hsla,
    pub title_bar: Hsla,
    pub danger: Hsla,
    pub radius: Pixels,
    pub radius_lg: Pixels,
    pub mono_font: SharedString,
}

impl Chrome {
    pub(crate) fn of(cx: &App) -> Self {
        let theme = cx.theme();
        Self {
            background: theme.background,
            foreground: theme.foreground,
            muted_foreground: theme.muted_foreground,
            secondary: theme.secondary,
            muted: theme.muted,
            border: theme.border,
            title_bar: theme.title_bar,
            danger: theme.danger,
            radius: theme.radius,
            radius_lg: theme.radius_lg,
            mono_font: theme.mono_font_family.clone(),
        }
    }
}

/// 主题切换时重绘当前视图。所有读取 `cx.theme()` 的实体都要订阅。
pub(crate) fn watch_theme<T: 'static>(cx: &mut Context<T>) {
    cx.observe_global::<gpui_kit::base::Theme>(|_, cx| cx.notify())
        .detach();
}

/// 工具面板：统一的内边距、边框、圆角与次级底色。
pub(crate) fn card(chrome: &Chrome) -> Div {
    v_flex()
        .gap_3()
        .p_4()
        .rounded(chrome.radius_lg)
        .border_1()
        .border_color(chrome.border)
        .bg(chrome.secondary)
}

pub(crate) fn pane_title(chrome: &Chrome, title: &str) -> Div {
    div()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(chrome.foreground)
        .child(title.to_string())
}

pub(crate) fn hint(chrome: &Chrome, text: &str) -> Div {
    div()
        .text_xs()
        .text_color(chrome.muted_foreground)
        .child(text.to_string())
}

pub(crate) fn copy_button(
    id: impl Into<ElementId>,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    Button::new(id)
        .outline()
        .small()
        .icon(IconName::Copy)
        .label("复制")
        .disabled(disabled)
        .on_click(on_click)
}

pub(crate) fn clear_button(
    id: impl Into<ElementId>,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .icon(IconName::Eraser)
        .label("清空")
        .disabled(disabled)
        .on_click(on_click)
}

pub(crate) fn toggle_button(
    id: impl Into<ElementId>,
    label: &str,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    Button::new(id)
        .ghost()
        .xsmall()
        .h_6()
        .px_3()
        .label(label.to_string())
        .selected(selected)
        .on_click(on_click)
}

/// 单行结果：左侧标签、可换行的等宽结果，以及右侧复制按钮。
pub(crate) fn result_row(
    chrome: &Chrome,
    label: &str,
    value: Option<String>,
    placeholder: &str,
    error: bool,
    copy: Button,
) -> Div {
    let value = match value {
        Some(text) => div()
            .flex_1()
            .min_w_0()
            .text_sm()
            .font_family(chrome.mono_font.clone())
            .text_color(if error {
                chrome.danger
            } else {
                chrome.foreground
            })
            .whitespace_normal()
            .child(text),
        None => div()
            .flex_1()
            .min_w_0()
            .text_xs()
            .text_color(chrome.muted_foreground)
            .whitespace_normal()
            .child(placeholder.to_string()),
    };

    h_flex()
        .w_full()
        .gap_2()
        .items_center()
        .child(
            div()
                .flex_shrink_0()
                .text_xs()
                .text_color(chrome.muted_foreground)
                .child(label.to_string()),
        )
        .child(value)
        .child(copy)
}
