//! List 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/list/
//! 要点：实现 `ListDelegate` 提供数据，`ListState::new(delegate, window, cx)` 持有状态，
//! `List::new(&state)` 渲染；`.searchable(true)` 可启用搜索框。
//! 顶部配置项实时切换搜索、选择与列表高度。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, IndexPath,
    list::{List, ListDelegate, ListItem, ListState},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("list-searchable", "searchable", true),
    ("list-selectable", "selectable", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("list-height", "height", &["160px", "240px", "320px"], 1)];

struct FruitDelegate {
    items: Vec<&'static str>,
}

impl ListDelegate for FruitDelegate {
    type Item = ListItem;

    fn sections_count(&self, _: &App) -> usize {
        1
    }

    fn items_count(&self, _section: usize, _: &App) -> usize {
        self.items.len()
    }

    fn set_selected_index(
        &mut self,
        _: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) {
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) -> Option<ListItem> {
        self.items.get(ix.row).map(|item| {
            ListItem::new(ix).child(div().w_full().px_3().py_2().child(format!(
                "{}  {}",
                ix.row + 1,
                item
            )))
        })
    }
}

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let searchable = example.options.flag("list-searchable", true);
    let selectable = example.options.flag("list-selectable", true);
    let height = [160., 240., 320.][example.options.choice("list-height", 1)];

    let options = example.options_panel(cx, FLAGS, CHOICES);

    // ListState::new 需要 &mut Window，因此通过当前视图所在的窗口构造状态。
    let entity_id = cx.entity_id();
    let state = cx
        .with_window(entity_id, |window, cx| {
            cx.new(|cx| {
                ListState::new(
                    FruitDelegate {
                        items: vec!["苹果", "香蕉", "橙子", "葡萄", "西瓜", "蓝莓"],
                    },
                    window,
                    cx,
                )
                .searchable(searchable)
                .selectable(selectable)
            })
        })
        .expect("示例视图应处于窗口中");

    let content = List::new(&state).h(px(height));

    let tip = "实现 ListDelegate 提供 sections_count/items_count/render_item；ListState::new(delegate, window, cx) 持有状态；List::new(&state) 渲染。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("List 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("List 以虚拟滚动展示同高条目，支持选择、键盘导航与搜索。顶部选项实时切换搜索、选择与高度。"),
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

crate::component_test_registration!("list");
