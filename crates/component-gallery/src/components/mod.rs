//! 组件示例集合。
//!
//! 每个组件在独立文件中实现，便于逐一学习与校验。

mod accordion;
mod alert;
mod alert_dialog;
mod attachment;
mod avatar;
mod badge;
mod breadcrumb;
mod bubble;
mod button;
mod calendar;
mod carousel;
mod chart;
mod checkbox;
mod clipboard;
mod collapsible;
mod color_picker;
mod combobox;
mod command;
mod data_table;
mod date_picker;
mod description_list;
mod dialog;
mod diff;
mod dock;
mod dropdown_button;
mod editor;
mod empty;
mod focus_trap;
mod form;
mod grid_layout;
mod group_box;
mod hover_card;
mod icon;
mod image;
mod input;
mod input_group;
mod kbd;
mod label;
mod list;
mod marker;
mod menu;
mod message;
mod message_scroller;
mod notification;
mod number_input;
mod otp_input;
mod pagination;
mod plot;
mod popover;
mod progress;
mod questionnaire;
mod radio;
mod rating;
mod resizable;
mod root_view;
mod scrollable;
mod select;
mod settings;
mod sheet;
mod shimmer;
mod sidebar;
mod skeleton;
mod slider;
mod speech;
mod spinner;
mod status_bar;
mod stepper;
mod switch;
mod table;
mod tabs;
mod tag;
mod text_view;
mod textarea;
mod theme;
mod time_field;
mod title_bar;
mod toggle;
mod toolbar;
mod tooltip;
mod tree;
mod virtual_list;

use crate::example::ComponentExample;
use gpui_kit::*;

/// 按组件 id 分发到对应示例文件。
pub(crate) fn render(
    example: &ComponentExample,
    window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> AnyElement {
    match example.component.id {
        "accordion" => accordion::render(example, window, cx).into_any_element(),
        "alert" => alert::render(example, window, cx).into_any_element(),
        "alert-dialog" => alert_dialog::render(example, window, cx).into_any_element(),
        "attachment" => attachment::render(example, window, cx).into_any_element(),
        "avatar" => avatar::render(example, window, cx).into_any_element(),
        "badge" => badge::render(example, window, cx).into_any_element(),
        "breadcrumb" => breadcrumb::render(example, window, cx).into_any_element(),
        "bubble" => bubble::render(example, window, cx).into_any_element(),
        "button" => button::render(example, window, cx).into_any_element(),
        "calendar" => calendar::render(example, window, cx).into_any_element(),
        "carousel" => carousel::render(example, window, cx).into_any_element(),
        "chart" => chart::render(example, window, cx).into_any_element(),
        "checkbox" => checkbox::render(example, window, cx).into_any_element(),
        "clipboard" => clipboard::render(example, window, cx).into_any_element(),
        "collapsible" => collapsible::render(example, window, cx).into_any_element(),
        "color-picker" => color_picker::render(example, window, cx).into_any_element(),
        "combobox" => combobox::render(example, window, cx).into_any_element(),
        "command" => command::render(example, window, cx).into_any_element(),
        "data-table" => data_table::render(example, window, cx).into_any_element(),
        "date-picker" => date_picker::render(example, window, cx).into_any_element(),
        "description-list" => description_list::render(example, window, cx).into_any_element(),
        "dialog" => dialog::render(example, window, cx).into_any_element(),
        "diff" => diff::render(example, window, cx).into_any_element(),
        "dock" => dock::render(example, window, cx).into_any_element(),
        "dropdown-button" => dropdown_button::render(example, window, cx).into_any_element(),
        "editor" => editor::render(example, window, cx).into_any_element(),
        "empty" => empty::render(example, window, cx).into_any_element(),
        "focus-trap" => focus_trap::render(example, window, cx).into_any_element(),
        "form" => form::render(example, window, cx).into_any_element(),
        "grid-layout" => grid_layout::render(example, window, cx).into_any_element(),
        "group-box" => group_box::render(example, window, cx).into_any_element(),
        "hover-card" => hover_card::render(example, window, cx).into_any_element(),
        "icon" => icon::render(example, window, cx).into_any_element(),
        "image" => image::render(example, window, cx).into_any_element(),
        "input" => input::render(example, window, cx).into_any_element(),
        "input-group" => input_group::render(example, window, cx).into_any_element(),
        "kbd" => kbd::render(example, window, cx).into_any_element(),
        "label" => label::render(example, window, cx).into_any_element(),
        "list" => list::render(example, window, cx).into_any_element(),
        "marker" => marker::render(example, window, cx).into_any_element(),
        "menu" => menu::render(example, window, cx).into_any_element(),
        "message" => message::render(example, window, cx).into_any_element(),
        "message-scroller" => message_scroller::render(example, window, cx).into_any_element(),
        "notification" => notification::render(example, window, cx).into_any_element(),
        "number-input" => number_input::render(example, window, cx).into_any_element(),
        "otp-input" => otp_input::render(example, window, cx).into_any_element(),
        "pagination" => pagination::render(example, window, cx).into_any_element(),
        "plot" => plot::render(example, window, cx).into_any_element(),
        "popover" => popover::render(example, window, cx).into_any_element(),
        "progress" => progress::render(example, window, cx).into_any_element(),
        "questionnaire" => questionnaire::render(example, window, cx).into_any_element(),
        "radio" => radio::render(example, window, cx).into_any_element(),
        "rating" => rating::render(example, window, cx).into_any_element(),
        "resizable" => resizable::render(example, window, cx).into_any_element(),
        "root-view" => root_view::render(example, window, cx).into_any_element(),
        "scrollable" => scrollable::render(example, window, cx).into_any_element(),
        "select" => select::render(example, window, cx).into_any_element(),
        "settings" => settings::render(example, window, cx).into_any_element(),
        "sheet" => sheet::render(example, window, cx).into_any_element(),
        "shimmer" => shimmer::render(example, window, cx).into_any_element(),
        "sidebar" => sidebar::render(example, window, cx).into_any_element(),
        "skeleton" => skeleton::render(example, window, cx).into_any_element(),
        "slider" => slider::render(example, window, cx).into_any_element(),
        "speech" => speech::render(example, window, cx).into_any_element(),
        "spinner" => spinner::render(example, window, cx).into_any_element(),
        "status-bar" => status_bar::render(example, window, cx).into_any_element(),
        "stepper" => stepper::render(example, window, cx).into_any_element(),
        "switch" => switch::render(example, window, cx).into_any_element(),
        "table" => table::render(example, window, cx).into_any_element(),
        "tabs" => tabs::render(example, window, cx).into_any_element(),
        "tag" => tag::render(example, window, cx).into_any_element(),
        "text-view" => text_view::render(example, window, cx).into_any_element(),
        "textarea" => textarea::render(example, window, cx).into_any_element(),
        "theme" => theme::render(example, window, cx).into_any_element(),
        "time-field" => time_field::render(example, window, cx).into_any_element(),
        "title-bar" => title_bar::render(example, window, cx).into_any_element(),
        "toggle" => toggle::render(example, window, cx).into_any_element(),
        "toolbar" => toolbar::render(example, window, cx).into_any_element(),
        "tooltip" => tooltip::render(example, window, cx).into_any_element(),
        "tree" => tree::render(example, window, cx).into_any_element(),
        "virtual-list" => virtual_list::render(example, window, cx).into_any_element(),
        _ => example.render_placeholder(cx).into_any_element(),
    }
}
