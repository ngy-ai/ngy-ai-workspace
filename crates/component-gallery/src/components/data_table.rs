//! Data Table 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/data-table/
//! 要点：实现 `TableDelegate` 提供 `Column` 与单元格；`TableState::new` 持有选择与排序状态；
//! `DataTable::new(&state).stripe(true)` 渲染，支持虚拟滚动与列管理。
//! 顶部配置项实时切换斑马纹、边框与表格高度。

use crate::example::ComponentExample;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    table::{Column, DataTable, TableDelegate, TableState},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("data-table-stripe", "stripe", true),
    ("data-table-bordered", "bordered", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("data-table-height", "height", &["140", "180", "260"], 1)];

struct User {
    name: &'static str,
    role: &'static str,
    city: &'static str,
}

struct UserDelegate {
    rows: Vec<User>,
    columns: Vec<Column>,
}

impl TableDelegate for UserDelegate {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        self.columns[col_ix].clone()
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let row = &self.rows[row_ix];
        let text = match col_ix {
            0 => row.name,
            1 => row.role,
            _ => row.city,
        };
        div().child(text).into_any_element()
    }
}

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let stripe = example.options.flag("data-table-stripe", true);
    let bordered = example.options.flag("data-table-bordered", true);
    let height_ix = example.options.choice("data-table-height", 1);
    let height = match height_ix {
        0 => 140.,
        2 => 260.,
        _ => 180.,
    };
    let options = example.options_panel(cx, FLAGS, CHOICES);

    let entity_id = cx.entity_id();
    let state = cx
        .with_window(entity_id, |window, cx| {
            cx.new(|cx| {
                TableState::new(
                    UserDelegate {
                        rows: vec![
                            User {
                                name: "张三",
                                role: "工程师",
                                city: "上海",
                            },
                            User {
                                name: "李四",
                                role: "设计师",
                                city: "北京",
                            },
                            User {
                                name: "王五",
                                role: "产品经理",
                                city: "深圳",
                            },
                        ],
                        columns: vec![
                            Column::new("name", "姓名").width(120.),
                            Column::new("role", "角色").width(120.),
                            Column::new("city", "城市").width(120.),
                        ],
                    },
                    window,
                    cx,
                )
            })
        })
        .expect("示例视图应处于窗口中");

    let content = div()
        .h(px(height))
        .child(DataTable::new(&state).stripe(stripe).bordered(bordered));
    let tip = "实现 TableDelegate 的 columns_count/rows_count/column/render_td；TableState::new(delegate, window, cx) 持有状态；DataTable::new(&state).stripe(true) 渲染。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Data Table 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            "Data Table 在 Table 之上增加虚拟滚动、列宽调整、排序与多种选择模式。",
                        ),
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

crate::component_test_registration!("data-table");
