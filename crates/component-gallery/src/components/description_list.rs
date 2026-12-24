//! Description List 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/description-list/
//! 要点：`.item(label, value, span)` 添加键值对，`.columns(n)` 设置列数，
//! `.separator()` 插入分隔行；`vertical()` 创建上下布局。
//! 顶部配置项实时切换列数与边框。

use crate::example::ComponentExample;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, description_list::DescriptionList, v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("description-list-bordered", "bordered", true)];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("description-list-columns", "columns", &["1", "2", "3"], 1)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let bordered = example.options.flag("description-list-bordered", true);
    let columns = example.options.choice("description-list-columns", 1) + 1;
    let options = example.options_panel(cx, FLAGS, CHOICES);

    let content = v_flex()
        .w_full()
        .gap_6()
        .child(
            DescriptionList::new()
                .columns(columns)
                .bordered(bordered)
                .item("姓名", "张三", 1)
                .item("邮箱", "zhangsan@example.com", 1)
                .item("部门", "研发部", 1)
                .item("职位", "工程师", 1)
                .separator()
                .item("备注", "这是一段跨两列的说明文字。", 2),
        )
        .child(
            DescriptionList::vertical()
                .bordered(bordered)
                .item("版本", "1.0.0", 1)
                .item("语言", "Rust", 1)
                .item("作者", "gpui-kit", 1),
        );
    let tip = "DescriptionList::new().columns(2) 设置两列；.item(label, value, span) 添加条目；.separator() 插入分隔；vertical() 切换为上下布局。";

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Description List 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Description List 以 label/value 成对展示只读信息，适合详情页与属性面板。"),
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

crate::component_test!("description-list");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "description-list",
            &[("description-list-bordered", true)],
            &[("description-list-columns", &["1", "2", "3"], 1)],
            cx,
        )
        .await;
    }
}
