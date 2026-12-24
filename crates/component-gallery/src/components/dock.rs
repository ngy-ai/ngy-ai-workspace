//! 停靠布局（Dock）示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/dock/
//! 要点：`DockSkin::dock_area(...)` 创建带外观的停靠区，`DockLayout` 描述面板树，
//! 面板同时实现 `BasePanel` 与 `Panel`，`DockArea::set_center(...)` 设置中心布局。
//! 顶部配置项实时切换分栏方向、文件栏宽度与面板顺序。

use crate::example::ComponentExample;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    dock::{BasePanel, DockLayout, DockSkin, Panel, PanelEvent, panel_handle},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("dock-swap", "swap_panels", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[
    ("dock-split", "split", &["h_split", "v_split"], 0),
    ("dock-files-width", "files_width", &["160", "200", "260"], 1),
];

/// 一个最小的只读面板，演示如何接入 Dock。
struct TextPanel {
    focus_handle: FocusHandle,
    text: &'static str,
}

impl EventEmitter<PanelEvent> for TextPanel {}
impl Focusable for TextPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
impl BasePanel for TextPanel {
    fn panel_name(&self) -> &'static str {
        "TextPanel"
    }
}
impl Panel for TextPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.text
    }
}
impl Render for TextPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().p_4().child(self.text)
    }
}

pub(crate) fn render(
    example: &ComponentExample,
    window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let swap = example.options.flag("dock-swap", false);
    let split_ix = example.options.choice("dock-split", 0);
    let width_ix = example.options.choice("dock-files-width", 1);
    let files_width = match width_ix {
        0 => 160.,
        2 => 260.,
        _ => 200.,
    };
    let options = example.options_panel(cx, FLAGS, CHOICES);

    // 真实应用中面板与 DockArea 由视图持有，在拥有 Window 的 new() 中创建。
    let (dock_area, dock_skin) = DockSkin::dock_area("main-dock", Some(1), window, cx);

    let files = cx.new(|cx| TextPanel {
        focus_handle: cx.focus_handle(),
        text: "文件列表",
    });
    let editor = cx.new(|cx| TextPanel {
        focus_handle: cx.focus_handle(),
        text: "编辑区",
    });

    let files_layout = DockLayout::tabs().panel_view(panel_handle(files), cx);
    let editor_layout = DockLayout::tabs().panel_view(panel_handle(editor), cx);
    let base = if split_ix == 1 {
        DockLayout::v_split()
    } else {
        DockLayout::h_split()
    };
    let layout = if swap {
        base.child(editor_layout, Some(px(files_width)))
            .child(files_layout, None)
    } else {
        base.child(files_layout, Some(px(files_width)))
            .child(editor_layout, None)
    };
    dock_area.update(cx, |area, cx| area.set_center(layout, window, cx));

    let _ = dock_skin;
    let content = div().h(px(320.)).child(dock_area);
    let tip = "DockSkin::dock_area(...) 创建带外观的停靠区；DockLayout::h_split()/v_split() 描述分栏；DockArea::set_center(...) 设置中心布局。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Dock 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("停靠布局把多个面板组织到可调整的分栏中，适合文件管理器与 IDE 风格的界面。"),
                ),
        )
        .child(options)
        .child(
            div()
                .w_full()
                .p_6()
                .rounded_xl()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(content),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(tip),
        )
}

crate::component_test_registration!("dock");
