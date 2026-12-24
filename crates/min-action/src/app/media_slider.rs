//! 可拖动的播放进度条：按下即定位，拖动时在进度条上方跟一枚时间气泡，
//! 视频还会在气泡里显示目标位置附近的缩略帧。
//!
//! 拖动状态放在 [`MediaPlayer`]（`PlaybackState::seeking`）里，进度条只负责把
//! 鼠标位置换算成目标时间并转发 begin / move / commit 三个动作。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, Bounds, Entity, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, Window, canvas, div, px, relative,
};
use gpui_kit::*;

use crate::palette::Palette;

use super::media_player::{MediaPlayer, PlaybackState, format_time, seek_target};
use super::rich_content::progress_ratio;
use super::style::{STAGE_BG, STAGE_FG, TEXT_SM};

/// 进度条的可视粗细。
const BAR_HEIGHT: Pixels = px(4.);
/// 命中区高度：比可视条高，鼠标好按。
const HIT_HEIGHT: Pixels = px(18.);
/// 拖动预览卡片宽度（视频按 16:9 显示）。
const PREVIEW_WIDTH: Pixels = px(176.);
/// 预览里帧的高度。
const PREVIEW_FRAME_HEIGHT: Pixels = px(99.);

/// 进度条：`state.seeking` 有值时会显示拖动气泡，松手才真正跳转。
pub(crate) fn seek_slider(
    player: &Entity<MediaPlayer>,
    state: &PlaybackState,
    preview: Option<Arc<RenderImage>>,
    palette: &Palette,
    id: &str,
) -> impl IntoElement {
    let duration = state.duration;
    let dragging = state.seeking;
    let ratio = progress_ratio(state.display_position(), duration);
    let bounds: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));

    let mut bar = div()
        .id(id.to_string())
        .test_support()
        .relative()
        .h(HIT_HEIGHT)
        .w_full()
        .flex()
        .items_center()
        .cursor_pointer()
        .child(
            canvas(
                {
                    let bounds = bounds.clone();
                    move |layout: Bounds<Pixels>, _window: &mut Window, _cx: &mut App| {
                        bounds.set(Some(layout));
                    }
                },
                |_layout, _token, _window: &mut Window, _cx: &mut App| {},
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .w_full()
                .h(BAR_HEIGHT)
                .rounded_full()
                .bg(palette.inactive_pill)
                .child(
                    div()
                        .w(relative(ratio))
                        .h_full()
                        .rounded_full()
                        .bg(palette.link),
                ),
        );

    let on_down = {
        let bounds = bounds.clone();
        let player = player.clone();
        move |event: &MouseDownEvent, _window: &mut Window, cx: &mut App| {
            if let Some(target) = target_at(&bounds, event.position, duration) {
                player.update(cx, |player, cx| player.begin_seek(target, cx));
            }
        }
    };
    let on_move = {
        let bounds = bounds.clone();
        let player = player.clone();
        move |event: &MouseMoveEvent, _window: &mut Window, cx: &mut App| {
            if player.read(cx).snapshot().seeking.is_none() {
                return;
            }
            if let Some(target) = target_at(&bounds, event.position, duration) {
                player.update(cx, |player, cx| player.move_seek(target, cx));
            }
        }
    };
    let commit = {
        let player = player.clone();
        move |_event: &MouseUpEvent, _window: &mut Window, cx: &mut App| {
            player.update(cx, |player, cx| player.commit_seek(cx));
        }
    };
    let commit_out = {
        let player = player.clone();
        move |_event: &MouseUpEvent, _window: &mut Window, cx: &mut App| {
            player.update(cx, |player, cx| player.commit_seek(cx));
        }
    };

    bar = bar
        .on_mouse_down(MouseButton::Left, on_down)
        .on_mouse_move(on_move)
        .on_mouse_up(MouseButton::Left, commit)
        .on_mouse_up_out(MouseButton::Left, commit_out);

    if let Some(target) = dragging {
        bar = bar.child(drag_bubble(target, preview.as_ref(), &bounds, ratio));
    }
    bar
}

/// 鼠标位置换算成目标时间：按进度条实际宽度取比例，越界夹紧。
fn target_at(
    bounds: &Rc<Cell<Option<Bounds<Pixels>>>>,
    position: Point<Pixels>,
    duration: Option<Duration>,
) -> Option<Duration> {
    let layout = bounds.get()?;
    let width = f32::from(layout.size.width);
    if width <= 0.0 {
        return None;
    }
    let ratio = (f32::from(position.x) - f32::from(layout.origin.x)) / width;
    seek_target(ratio, duration)
}

/// 拖动气泡：视频给缩略帧 + 时间，音频只给时间；水平位置跟着手指。
fn drag_bubble(
    target: Duration,
    preview: Option<&Arc<RenderImage>>,
    bounds: &Rc<Cell<Option<Bounds<Pixels>>>>,
    ratio: f32,
) -> impl IntoElement {
    let width = bounds
        .get()
        .map_or(0.0, |layout| f32::from(layout.size.width));
    let card = f32::from(PREVIEW_WIDTH);
    let left = (ratio * width - card / 2.0).clamp(0.0, (width - card).max(0.0));
    let time = div()
        .text_size(TEXT_SM)
        .text_color(STAGE_FG)
        .child(format_time(target));
    let mut bubble = div()
        .absolute()
        .left(px(left))
        .bottom(HIT_HEIGHT + px(2.))
        .w(PREVIEW_WIDTH)
        .rounded_md()
        .bg(STAGE_BG)
        .p_1()
        .flex()
        .flex_col()
        .items_center()
        .gap_1();
    if let Some(frame) = preview {
        bubble = bubble.child(
            img(frame.clone())
                .w_full()
                .h(PREVIEW_FRAME_HEIGHT)
                .object_fit(ObjectFit::Contain)
                .rounded_sm(),
        );
    }
    bubble.child(time)
}
