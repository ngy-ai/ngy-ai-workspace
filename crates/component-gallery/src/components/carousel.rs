//! 轮播（Carousel）示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/carousel/
//! 要点：`CarouselState::new(n)` 管理页数，`CarouselContent` 装载 `CarouselItem`，
//! `CarouselPrevious/Next` 提供前后翻页，`CarouselPagination` 显示分页指示。
//! 顶部配置项控制是否循环播放与初始选中页。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    carousel::{
        Carousel, CarouselContent, CarouselItem, CarouselNext, CarouselPagination,
        CarouselPaginationItem, CarouselPrevious, CarouselState,
    },
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[("carousel-looping", "looping", false)];
static CHOICES: &[(&str, &str, &[&str], usize)] =
    &[("carousel-start", "start", &["1", "2", "3"], 0)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let looping = example.options.flag("carousel-looping", false);
    let start = example.options.choice("carousel-start", 0);

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let state = cx.new(|_| {
        CarouselState::new(3)
            .with_looping(looping)
            .with_selected_index(start)
    });
    let slide = |text: &'static str| {
        div()
            .h(px(160.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_lg()
            .bg(cx.theme().muted)
            .child(text)
    };

    let content = Carousel::new("demo-carousel", &state)
        .h(px(220.))
        .child(
            CarouselContent::new(&state)
                .child(CarouselItem::new("slide-1", 0, &state).child(slide("第一页 · 项目概览")))
                .child(CarouselItem::new("slide-2", 1, &state).child(slide("第二页 · 数据统计")))
                .child(CarouselItem::new("slide-3", 2, &state).child(slide("第三页 · 团队动态"))),
        )
        .child(CarouselPrevious::new(&state))
        .child(CarouselNext::new(&state))
        .child(CarouselPagination::new().children((0..3).map(|index| {
            CarouselPaginationItem::new(("page", index), index, &state)
                .child((index + 1).to_string())
        })));

    let tip = format!(
        "最近操作：{}。CarouselState::new(n) 决定页数；CarouselItem 的索引与分页项索引一致。",
        example.last_action.as_deref().unwrap_or("无")
    );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Carousel 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("轮播用于在有限空间内浏览一组相关内容，支持按钮翻页与分页指示。顶部选项实时切换循环与初始页。"),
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
                .child(v_flex().child(content)),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(tip),
        )
}

crate::component_test_registration!("carousel");
