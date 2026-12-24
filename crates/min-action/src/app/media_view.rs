//! 备注阅读视图里的媒体播放器外壳：视频是「16:9 舞台 + 控制条」，音频是播放器卡片，
//! 视频还能在普通新窗口或全屏窗口中播放。
//!
//! 播放本身由 [`MediaPlayer`] 负责（ffmpeg 抽帧、rodio 出声）；这里只排布画面与按钮。
//! 舞台在没有画面时也占住固定高度，点播放不会把下方内容挤下去。

use std::path::Path;
use std::time::Duration;

use gpui::{App, Bounds, Entity, Window, canvas, div, px};
use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::*;

use crate::model::MediaKind;
use crate::palette::Palette;

use super::media_player::{MediaPlayer, format_time};
use super::media_preview::PlayGate;
use super::media_slider;
use super::rich_content::MediaUi;
use super::style::{STAGE_BG, STAGE_BUTTON, STAGE_FG, STAGE_FG_MUTED, TEXT_MD, TEXT_SM};

mod window;

use window::{VideoTarget, open_fullscreen_video_window, open_windowed_video_window};

/// 还没量到可用宽度时的默认舞台高度。
const STAGE_HEIGHT: Pixels = px(320.);
/// 画面高度上限：竖屏视频按宽度铺满会高得离谱，到顶就退回以高度为准。
const MAX_HEIGHT: Pixels = px(480.);
/// 宽高比的夹紧范围：比例离谱的文件也不至于把排版挤坏。
const MIN_ASPECT: f32 = 0.3;
const MAX_ASPECT: f32 = 3.0;
/// 播放前的默认宽高比（没有画面可量时按 16:9 排）。
const FALLBACK_ASPECT: f32 = 16.0 / 9.0;

/// 舞台尺寸：宽度优先铺满可用宽度，高度按宽高比算；高过上限、或还没量到宽度时退回高度基准。
fn stage_size(available_width: Pixels, aspect: f32) -> (Pixels, Pixels) {
    let ratio = aspect.clamp(MIN_ASPECT, MAX_ASPECT);
    if available_width <= px(0.) {
        return (STAGE_HEIGHT * ratio, STAGE_HEIGHT);
    }
    let height = available_width / ratio;
    if height > MAX_HEIGHT {
        (MAX_HEIGHT * ratio, MAX_HEIGHT)
    } else {
        (available_width, height)
    }
}

/// 视频卡片：舞台（占位 / 最新一帧）+ 播放控制条。
pub(crate) fn video_card(
    ui: &MediaUi,
    path: &Path,
    label: &str,
    index: usize,
    palette: &Palette,
) -> AnyElement {
    video_card_with_gate(ui, path, label, index, palette, None)
}

/// 视频卡片：可附带播放拦截回调（S3 大文件按需下载）。
pub(crate) fn video_card_with_gate(
    ui: &MediaUi,
    path: &Path,
    label: &str,
    index: usize,
    palette: &Palette,
    gate: Option<PlayGate>,
) -> AnyElement {
    let active = ui.state.is_active(path);
    let paused = ui.state.paused;
    // 进度只属于正在播的那一份：别的媒体在播时这张卡不该显示它的时间。
    let duration = if active { ui.state.duration } else { None };
    let frame = ui.frame.clone().filter(|_| active);

    let stage_player = ui.player.clone();
    let stage_path = path.to_path_buf();
    let stage_gate = gate.clone();
    // 画面框按视频宽高比铺开：横屏铺满整行，竖屏限高居中，两侧都不再留宽黑边。
    let aspect = ui
        .state
        .aspect
        .filter(|_| active)
        .unwrap_or(FALLBACK_ASPECT);
    let (frame_width, frame_height) = stage_size(ui.stage_width.unwrap_or(px(0.)), aspect);
    let mut surface = div()
        .w(frame_width)
        .h_full()
        .rounded_md()
        .bg(STAGE_BG)
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center();
    surface = match frame {
        Some(frame) => surface.child(img(frame).size_full().object_fit(ObjectFit::Contain)),
        None => surface.child(stage_placeholder(label)),
    };
    let measure_player = ui.player.clone();
    let stage = div()
        .id(format!("media-stage-{index}"))
        .relative()
        .w_full()
        .h(frame_height)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(
            // 量一次整行可用宽度，交给播放器记着，下一帧就能按它排画面。
            canvas(
                move |layout: Bounds<Pixels>, _window: &mut Window, cx: &mut App| {
                    let width = layout.size.width;
                    // 放到帧末再写回，避免在排版中途改动触发重排。
                    cx.defer(move |cx| {
                        measure_player.update(cx, |player, cx| player.set_stage_width(width, cx));
                    });
                },
                |_layout, _token, _window: &mut Window, _cx: &mut App| {},
            )
            .absolute()
            .inset_0(),
        )
        .child(surface)
        .on_click(move |_ev, window, cx| {
            if active {
                stage_player.update(cx, |player, cx| player.toggle_pause(cx));
            } else {
                play_or_gate(
                    &stage_player,
                    &stage_path,
                    MediaKind::Video,
                    stage_gate.as_ref(),
                    window,
                    cx,
                );
            }
        });

    let mut bar = div().flex().items_center().gap_2().w_full();
    if active {
        let toggle_player = ui.player.clone();
        bar = bar
            .child(card_button(
                format!("media-toggle-{index}"),
                if paused { "继续" } else { "暂停" },
                palette,
                move |_window, cx| {
                    toggle_player.update(cx, |player, cx| player.toggle_pause(cx));
                },
            ))
            .child(stop_button(ui.player.clone(), index, palette));
    } else {
        let play_player = ui.player.clone();
        let play_path = path.to_path_buf();
        let play_gate = gate.clone();
        bar = bar.child(card_button(
            format!("media-play-{index}"),
            "播放",
            palette,
            move |window, cx| {
                play_or_gate(
                    &play_player,
                    &play_path,
                    MediaKind::Video,
                    play_gate.as_ref(),
                    window,
                    cx,
                );
            },
        ));
    }
    bar = bar
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(media_slider::seek_slider(
                    &ui.player,
                    &ui.state,
                    ui.preview.clone(),
                    palette,
                    &format!("seek-video-{index}"),
                )),
        )
        .child(time_label(ui.state.display_position(), duration, palette))
        .child(open_in_window_button(ui, path, label, index, gate.clone()))
        .child(fullscreen_button(ui, path, label, index, gate));

    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .child(stage)
        .child(bar)
        .into_any_element()
}

/// 音频卡片：播放器式的一行标题 + 进度与时间。
pub(crate) fn audio_card(
    ui: &MediaUi,
    path: &Path,
    label: &str,
    index: usize,
    palette: &Palette,
) -> AnyElement {
    audio_card_with_gate(ui, path, label, index, palette, None)
}

/// 音频卡片：可附带播放拦截回调（S3 大文件按需下载）。
pub(crate) fn audio_card_with_gate(
    ui: &MediaUi,
    path: &Path,
    label: &str,
    index: usize,
    palette: &Palette,
    gate: Option<PlayGate>,
) -> AnyElement {
    let active = ui.state.is_active(path);
    let paused = ui.state.paused;
    let duration = if active { ui.state.duration } else { None };

    let toggle_player = ui.player.clone();
    let play_path = path.to_path_buf();
    let toggle_gate = gate;
    let mut row = div()
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .child(
            div()
                .id(format!("audio-toggle-{index}"))
                .test_support()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .size(px(30.))
                .rounded_full()
                .bg(palette.accent)
                .text_color(palette.accent_fg)
                .text_size(TEXT_SM)
                .cursor_pointer()
                .child(if active && !paused { "❚❚" } else { "▶" })
                .on_click(move |_ev, window, cx| {
                    if active {
                        toggle_player.update(cx, |player, cx| player.toggle_pause(cx));
                    } else {
                        play_or_gate(
                            &toggle_player,
                            &play_path,
                            MediaKind::Audio,
                            toggle_gate.as_ref(),
                            window,
                            cx,
                        );
                    }
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(TEXT_MD)
                .child(label.to_string()),
        );
    if active {
        row = row.child(stop_button(ui.player.clone(), index, palette));
    }

    div()
        .id(format!("media-audio-{index}"))
        .w_full()
        .flex()
        .flex_col()
        .gap_2()
        .p_2()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .child(row)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(media_slider::seek_slider(
                            &ui.player,
                            &ui.state,
                            ui.preview.clone(),
                            palette,
                            &format!("seek-audio-{index}"),
                        )),
                )
                .child(time_label(ui.state.display_position(), duration, palette)),
        )
        .into_any_element()
}

/// 有播放拦截时把点击交给调用方（例如触发大文件下载），否则直接开始播放。
fn play_or_gate(
    player: &Entity<MediaPlayer>,
    path: &Path,
    kind: MediaKind,
    gate: Option<&PlayGate>,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(gate) = gate {
        gate(path, kind, window, cx);
    } else {
        let player = player.clone();
        let path = path.to_path_buf();
        player.update(cx, |player, cx| player.play(&path, kind, cx));
    }
}

/// 舞台上的占位：圆形播放三角 + 文件名，明确「这里能点」。
pub(super) fn stage_placeholder(label: &str) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(48.))
                .rounded_full()
                .bg(STAGE_BUTTON)
                .text_color(STAGE_FG)
                .text_size(px(18.))
                .child("▶"),
        )
        .child(
            div()
                .max_w(px(320.))
                .truncate()
                .text_size(TEXT_SM)
                .text_color(STAGE_FG_MUTED)
                .child(label.to_string()),
        )
}

/// 卡片上的小按钮：浅底胶囊。
fn card_button(
    id: String,
    label: &'static str,
    palette: &Palette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .test_support()
        .flex_shrink_0()
        .px_2()
        .py_1()
        .rounded_md()
        .bg(palette.inactive_pill)
        .text_color(palette.text)
        .text_size(TEXT_SM)
        .cursor_pointer()
        .child(label)
        .on_click(move |_ev, window, cx| on_click(window, cx))
}

fn stop_button(player: Entity<MediaPlayer>, index: usize, palette: &Palette) -> impl IntoElement {
    card_button(
        format!("media-stop-{index}"),
        "停止",
        palette,
        move |_window, cx| {
            player.update(cx, |player, cx| player.stop(cx));
        },
    )
}

fn time_label(
    position: Duration,
    duration: Option<Duration>,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .text_size(TEXT_SM)
        .text_color(palette.text_muted2)
        .child(match duration {
            Some(total) => format!("{} / {}", format_time(position), format_time(total)),
            None => format_time(position),
        })
}

/// 「在新窗口打开」按钮：把当前视频放到普通独立窗口里，和主窗口共享播放状态。
fn open_in_window_button(
    ui: &MediaUi,
    path: &Path,
    label: &str,
    index: usize,
    gate: Option<PlayGate>,
) -> impl IntoElement {
    let target = VideoTarget {
        player: ui.player.clone(),
        path: path.to_path_buf(),
        label: label.to_string(),
        gate,
    };
    Button::new(format!("media-open-window-{index}"))
        .ghost()
        .small()
        .icon(IconName::ExternalLink)
        .accessibility_label("在新窗口打开")
        .tooltip("在新窗口打开")
        .on_click(move |_ev, _window, cx| {
            open_windowed_video_window(target.clone(), cx);
        })
}

/// 「全屏」按钮：打开一个独立的全屏播放窗口。
fn fullscreen_button(
    ui: &MediaUi,
    path: &Path,
    label: &str,
    index: usize,
    gate: Option<PlayGate>,
) -> impl IntoElement {
    let target = VideoTarget {
        player: ui.player.clone(),
        path: path.to_path_buf(),
        label: label.to_string(),
        gate,
    };
    Button::new(format!("media-fullscreen-{index}"))
        .ghost()
        .small()
        .icon(IconName::Fullscreen)
        .accessibility_label("全屏")
        .tooltip("全屏")
        .on_click(move |_ev, _window, cx| {
            open_fullscreen_video_window(target.clone(), cx);
        })
}

#[cfg(test)]
mod tests {
    use super::{MAX_HEIGHT, MIN_ASPECT, STAGE_HEIGHT, px, stage_size};

    #[test]
    fn landscape_video_fills_the_available_width() {
        let (width, height) = stage_size(px(800.), 16.0 / 9.0);
        assert!((f32::from(width) - 800.0).abs() < 0.5, "横屏应铺满宽度");
        assert!((f32::from(height) - 450.0).abs() < 0.5);
    }

    #[test]
    fn tall_video_stops_at_the_height_cap() {
        let (width, height) = stage_size(px(800.), 0.5);
        assert_eq!(height, MAX_HEIGHT, "竖屏不能高到占满整屏");
        assert!((f32::from(width) - f32::from(MAX_HEIGHT) * 0.5).abs() < 0.5);
    }

    #[test]
    fn absurd_aspects_are_clamped() {
        let (narrow, _) = stage_size(px(800.), 0.01);
        assert!((f32::from(narrow) - f32::from(MAX_HEIGHT) * MIN_ASPECT).abs() < 0.5);
        let (wide, _) = stage_size(px(800.), 20.0);
        assert!((f32::from(wide) - 800.0).abs() < 0.5, "超宽视频仍铺满宽度");
    }

    #[test]
    fn falls_back_before_the_width_is_measured() {
        let (width, height) = stage_size(px(0.), 16.0 / 9.0);
        assert_eq!(height, STAGE_HEIGHT, "还没量到宽度时用默认高度");
        assert!((f32::from(width) - f32::from(STAGE_HEIGHT) * (16.0 / 9.0)).abs() < 0.5);
    }
}
