//! Table 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/table/
//! 要点：`.child(...)` 组合 TableHeader/TableBody/TableRow/TableHead/TableCell，
//! 表头与表体语义分离；TableCaption 可补充表格说明。
//! 顶部配置项切换表格尺寸与标题说明。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    table::{Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow},
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("table-caption", "caption", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "table-size",
    "size",
    &["XSmall", "Small", "Medium", "Large"],
    2,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let caption = example.options.flag("table-caption", true);
    let size = example.options.choice("table-size", 2);

    let mut table = Table::new()
        .child(
            TableHeader::new().child(
                TableRow::new().children(
                    ["姓名", "邮箱", "金额"]
                        .iter()
                        .map(|c| TableHead::new().child(*c)),
                ),
            ),
        )
        .child(
            TableBody::new().children(
                [
                    ["张三", "zhangsan@example.com", "¥100.00"],
                    ["李四", "lisi@example.com", "¥200.00"],
                    ["王五", "wangwu@example.com", "¥300.00"],
                ]
                .iter()
                .map(|r| TableRow::new().children(r.iter().map(|c| TableCell::new().child(*c)))),
            ),
        );
    if caption {
        table = table.child(TableCaption::new().child("最近三个月的发票记录。"));
    }
    let content = match size {
        0 => table.xsmall(),
        1 => table.small(),
        3 => table.large(),
        _ => table,
    };

    let options = example.options_panel(cx, FLAGS, CHOICES);
    let tip = "Table::new() 组合 TableHeader/TableBody/TableRow/TableHead/TableCell；.children(...) 批量添加同行单元格；TableCaption 补充表格说明。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Table 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Table 以行列结构展示并比较数据，是无状态、可自由组合的基础表格。顶部选项实时切换尺寸与标题说明。"),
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

crate::component_test!("table");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "table",
            &[("table-caption", true)],
            &[("table-size", &["XSmall", "Small", "Medium", "Large"], 2)],
            cx,
        )
        .await;
    }
}
