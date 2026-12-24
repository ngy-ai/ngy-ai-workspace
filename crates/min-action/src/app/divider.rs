//! 两栏之间的竖向分隔条：按住左右拖动，调整一侧的宽度。

use super::*;
use crate::palette::Palette;

/// 分隔条上可见的竖线宽度，以及整条命中区域的宽度。
const DIVIDER_LINE_WIDTH: f32 = 1.0;
pub(crate) const DIVIDER_HIT_WIDTH: f32 = 7.0;

/// 被拖动的分隔条；每个回调只响应对应那一条的拖动。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Divider {
    /// 结构树与内容区之间。
    Structure,
    /// 待办列表与备注面板之间。
    TodoList,
}

impl Divider {
    /// 元素 id：重渲染时保持拖动目标稳定。
    fn id(self) -> &'static str {
        match self {
            Divider::Structure => "structure-resize",
            Divider::TodoList => "todo-list-resize",
        }
    }
}

/// 渲染一条竖向分隔条。
///
/// `begin` / `resize` / `end` 是根视图上的三个动作：按下记起点、拖动改宽度、松手清状态。
/// 拖动用 `on_drag_move` 而不是 `on_mouse_move`：鼠标一旦离开这条窄带，普通移动事件就不再
/// 派发给它，宽度会跟不动；`on_drag_move` 在捕获阶段收到全部移动事件，正好适合调整尺寸。
pub(crate) fn resize_handle<T: 'static>(
    which: Divider,
    palette: &Palette,
    entity: Entity<T>,
    begin: fn(&mut T, f32),
    resize: fn(&mut T, f32),
    end: fn(&mut T),
) -> impl IntoElement {
    let hover_bg = palette.selected;
    let line = palette.border;
    let down_entity = entity.clone();
    let drag_entity = entity.clone();
    let up_entity = entity.clone();
    let up_out_entity = entity;
    div()
        .id(which.id())
        .occlude()
        .flex()
        .justify_center()
        .w(px(DIVIDER_HIT_WIDTH))
        .h_full()
        .flex_shrink_0()
        .cursor_col_resize()
        .hover(move |this| this.bg(hover_bg))
        .child(div().w(px(DIVIDER_LINE_WIDTH)).h_full().bg(line))
        .on_mouse_down(
            MouseButton::Left,
            move |event: &MouseDownEvent, _window, cx| {
                down_entity.update(cx, |root, cx| {
                    begin(root, event.position.x.as_f32());
                    cx.notify();
                });
            },
        )
        .on_drag(which, |_, _, _, cx| {
            // 拖动的反馈就是面板宽度本身，不需要跟着鼠标的幽灵视图。
            cx.stop_propagation();
            cx.new(|_| Empty)
        })
        .on_drag_move(move |event: &DragMoveEvent<Divider>, _window, cx| {
            // 两条分隔条共用同一种拖动载荷，只让被按住的那条改宽度。
            if *event.drag(cx) != which {
                return;
            }
            drag_entity.update(cx, |root, cx| {
                resize(root, event.event.position.x.as_f32());
                cx.notify();
            });
        })
        .on_mouse_up(MouseButton::Left, move |_event, _window, cx| {
            up_entity.update(cx, |root, _cx| end(root));
        })
        .on_mouse_up_out(MouseButton::Left, move |_event, _window, cx| {
            up_out_entity.update(cx, |root, _cx| end(root));
        })
}
