//! 独立视频播放窗口：普通新窗口与全屏窗口共享同一套播放器状态。
//!
//! 普通新窗口从视频卡片的「在新窗口打开」按钮打开，保留系统标题栏，打开时显示
//! 播放控制条，鼠标空闲后自动收起；控制条右侧提供全屏图标按钮，可在当前窗口
//! 进入 / 退出全屏。全屏窗口从「全屏」按钮打开，以系统全屏模式显示，默认只显示
//! 视频画面，鼠标移动时浮出文件名与播放控制条，停一会儿自动收起。独立全屏窗口
//! 按 `Esc` 关闭；普通窗口进入全屏后按 `Esc` 退回普通窗口，主窗口保持原样。

use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    App, ClickEvent, Context, ElementId, Entity, FocusHandle, KeyDownEvent, Render, Task, Window,
    div, linear_color_stop, linear_gradient, px,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::*;

use crate::model::MediaKind;
use crate::palette::Palette;

use super::super::media_player::{MediaPlayer, format_time};
use super::super::media_slider;
use super::super::style::{
    STAGE_BG, STAGE_BUTTON, STAGE_BUTTON_HOVER, STAGE_FG, STAGE_FG_MUTED, STAGE_OVERLAY_BOTTOM,
    STAGE_OVERLAY_CLEAR, STAGE_OVERLAY_TOP, TEXT_MD, TEXT_SM,
};
use super::PlayGate;
use super::stage_placeholder;

/// 鼠标停住多久后自动收起控制层。
const CONTROLS_HIDE_DELAY: Duration = Duration::from_secs(3);

/// 一屏播放需要的最小上下文：谁在播、播哪个文件、文件名怎么写。
#[derive(Clone)]
pub(crate) struct VideoTarget {
    pub(crate) player: Entity<MediaPlayer>,
    pub(crate) path: PathBuf,
    pub(crate) label: String,
    /// 未下载的大文件在点击播放时先触发下载。
    pub(crate) gate: Option<PlayGate>,
}

/// 独立播放窗口的两种形态。
#[derive(Clone, Copy, PartialEq, Eq)]
enum PlayerWindowMode {
    /// 独立的系统全屏窗口，默认隐藏控制层，按 `Esc` 关闭。
    Fullscreen,
    /// 普通窗口，打开时显示控制层，空闲后自动收起，可在当前窗口切换全屏。
    Windowed,
}

/// 在新窗口中打开全屏播放器：新窗口默认全屏，按 `Esc` 关闭窗口。
pub(crate) fn open_fullscreen_video_window(video: VideoTarget, cx: &mut App) {
    open_player_window(video, PlayerWindowMode::Fullscreen, cx);
}

/// 在普通新窗口中打开视频播放器：保留窗口标题栏，和主窗口共享播放状态。
pub(crate) fn open_windowed_video_window(video: VideoTarget, cx: &mut App) {
    open_player_window(video, PlayerWindowMode::Windowed, cx);
}

fn open_player_window(video: VideoTarget, mode: PlayerWindowMode, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(960.), px(720.)), cx);
    let title = format!("{} — Ngy 工作台", video.label);
    let window_bounds = match mode {
        PlayerWindowMode::Fullscreen => WindowBounds::Fullscreen(bounds),
        PlayerWindowMode::Windowed => WindowBounds::Windowed(bounds),
    };
    let options = WindowOptions {
        window_bounds: Some(window_bounds),
        window_min_size: Some(size(px(640.), px(480.))),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        let view = cx.new(|cx| VideoPlayerWindow::new(video, mode, cx));
        let focus = view.read(cx).focus_handle().clone();
        window.focus(&focus, cx);
        view
    })
    .detach_and_log_err(cx);
}

/// 独立播放窗口：视频画面铺满整窗，控制层随鼠标活动出现、空闲后自动收起。
struct VideoPlayerWindow {
    video: VideoTarget,
    /// 窗口身份：决定元素 id 前缀与独立全屏窗口的关闭语义。
    mode: PlayerWindowMode,
    /// 当前是否处于全屏；普通窗口可在原地切换，独立全屏窗口始终为 true。
    fullscreen: bool,
    focus: FocusHandle,
    controls_visible: bool,
    controls_hovered: bool,
    was_seeking: bool,
    hide_task: Option<Task<()>>,
}

impl VideoPlayerWindow {
    fn new(video: VideoTarget, mode: PlayerWindowMode, cx: &mut Context<Self>) -> Self {
        // 播放器状态（进度、暂停、最新一帧）一变就要重画这一层。
        cx.observe(&video.player, |this, player, cx| {
            let seeking = player.read(cx).snapshot().seeking.is_some();
            if this.was_seeking && !seeking {
                this.was_seeking = false;
                this.restart_hide_timer(cx);
            } else if seeking != this.was_seeking {
                this.was_seeking = seeking;
            }
            cx.notify();
        })
        .detach();
        cx.observe_global::<gpui_kit::base::Theme>(|_, cx| cx.notify())
            .detach();
        let was_seeking = video.player.read(cx).snapshot().seeking.is_some();
        let fullscreen = mode == PlayerWindowMode::Fullscreen;
        let controls_visible = !fullscreen;
        let mut window = Self {
            video,
            mode,
            fullscreen,
            focus: cx.focus_handle(),
            controls_visible,
            controls_hovered: false,
            was_seeking,
            hide_task: None,
        };
        if controls_visible {
            window.restart_hide_timer(cx);
        }
        window
    }

    /// 焦点句柄：窗口建好后把焦点交给它，`Esc` 才收得到。
    fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// 窗口内元素 id 前缀：全屏与普通窗口各自独立，避免测试和状态串扰。
    fn prefix(&self) -> &'static str {
        match self.mode {
            PlayerWindowMode::Fullscreen => "fullscreen",
            PlayerWindowMode::Windowed => "video-window",
        }
    }

    /// 切换普通窗口的全屏状态；独立全屏窗口不提供原地切换。
    fn set_fullscreen(&mut self, fullscreen: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != PlayerWindowMode::Windowed || self.fullscreen == fullscreen {
            return;
        }
        self.fullscreen = fullscreen;
        window.toggle_fullscreen();
        self.controls_visible = true;
        self.restart_hide_timer(cx);
        cx.notify();
    }

    fn toggle_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = !self.fullscreen;
        self.set_fullscreen(next, window, cx);
    }

    /// 退出全屏：独立全屏窗口关闭自身，普通窗口回到原来的窗口大小。
    fn exit_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == PlayerWindowMode::Fullscreen {
            window.remove_window();
        } else {
            self.set_fullscreen(false, window, cx);
        }
    }

    /// 鼠标在窗口里移动：显示控制层，并重新开始自动收起计时。
    fn show_controls(&mut self, cx: &mut Context<Self>) {
        if !self.controls_visible {
            self.controls_visible = true;
            cx.notify();
        }
        self.restart_hide_timer(cx);
    }

    /// 重新开始自动收起计时；鼠标停在控制条上或正在拖动进度条时不计时。
    fn restart_hide_timer(&mut self, cx: &mut Context<Self>) {
        self.hide_task = None;
        if !self.controls_visible
            || self.controls_hovered
            || self.video.player.read(cx).snapshot().seeking.is_some()
        {
            return;
        }
        self.hide_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CONTROLS_HIDE_DELAY).await;
            this.update(cx, |this, cx| {
                let seeking = this.video.player.read(cx).snapshot().seeking.is_some();
                if this.controls_hovered || seeking {
                    return;
                }
                this.hide_controls(cx);
            })
            .ok();
        }));
    }

    fn hide_controls(&mut self, cx: &mut Context<Self>) {
        self.hide_task = None;
        if self.controls_visible {
            self.controls_visible = false;
            cx.notify();
        }
    }

    /// 鼠标进出控制条：停在控制条上时保持显示，离开后重新计时。
    fn set_controls_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.controls_hovered == hovered {
            return;
        }
        self.controls_hovered = hovered;
        if hovered {
            self.hide_task = None;
        } else {
            self.restart_hide_timer(cx);
        }
    }

    /// 顶栏：文件名 + 退出全屏，叠在画面上方（全屏状态）。
    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let prefix = self.prefix();
        div()
            .id(format!("{prefix}-top-bar"))
            .test_support()
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_6()
            .py_4()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(STAGE_OVERLAY_TOP, 0.0),
                linear_color_stop(STAGE_OVERLAY_CLEAR, 1.0),
            ))
            .on_hover(cx.listener(|this, hovered: &bool, _window, cx| {
                this.set_controls_hovered(*hovered, cx);
            }))
            .child(
                div()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(TEXT_MD)
                    .text_color(STAGE_FG)
                    .child(self.video.label.clone()),
            )
            .child(stage_button(
                format!("{prefix}-exit"),
                "退出全屏",
                cx.listener(|this, _ev, window, cx| this.exit_fullscreen(window, cx)),
            ))
    }

    /// 底栏：播放 / 暂停、停止、进度条与时间。
    fn bottom_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let prefix = self.prefix();
        let state = self.video.player.read(cx).snapshot();
        let active = state.is_active(&self.video.path);
        let paused = state.paused;
        let duration = if active { state.duration } else { None };
        let preview = self
            .video
            .player
            .read(cx)
            .preview_frame()
            .filter(|_| active);
        let palette = Palette::from_cx(cx);

        let toggle_player = self.video.player.clone();
        let toggle_path = self.video.path.clone();
        let toggle_gate = self.video.gate.clone();
        let toggle = stage_button(
            format!("{prefix}-toggle"),
            if active && !paused {
                "暂停"
            } else if active {
                "继续"
            } else {
                "播放"
            },
            move |_ev, window, cx| {
                if active {
                    toggle_player.update(cx, |player, cx| player.toggle_pause(cx));
                } else if let Some(gate) = &toggle_gate {
                    gate(&toggle_path, MediaKind::Video, window, cx);
                } else {
                    toggle_player.update(cx, |player, cx| {
                        player.play(&toggle_path, MediaKind::Video, cx);
                    });
                }
            },
        );

        let stop_player = self.video.player.clone();
        let stop = stage_button(
            format!("{prefix}-stop"),
            "停止",
            move |_ev, _window, cx| {
                stop_player.update(cx, |player, cx| player.stop(cx));
            },
        );

        let seek_id = format!("seek-{prefix}");
        let seek =
            media_slider::seek_slider(&self.video.player, &state, preview, &palette, &seek_id);

        let mut row = div().flex().items_center().gap_3().w_full().child(toggle);
        if active {
            row = row.child(stop);
        }
        row = row.child(div().flex_1().min_w(px(0.)).child(seek)).child(
            div()
                .flex_shrink_0()
                .text_size(TEXT_SM)
                .text_color(STAGE_FG_MUTED)
                .child(match duration {
                    Some(total) => format!(
                        "{} / {}",
                        format_time(state.display_position()),
                        format_time(total)
                    ),
                    None => format_time(state.display_position()),
                }),
        );
        if self.mode == PlayerWindowMode::Windowed {
            let label = if self.fullscreen {
                "退出全屏"
            } else {
                "全屏"
            };
            let icon = if self.fullscreen {
                IconName::Minimize
            } else {
                IconName::Fullscreen
            };
            let variant = ButtonCustomVariant::new(cx)
                .foreground(STAGE_FG)
                .hover(STAGE_BUTTON_HOVER)
                .active(STAGE_BUTTON_HOVER);
            row = row.child(
                Button::new(format!("{prefix}-fullscreen"))
                    .custom(variant)
                    .bg(STAGE_BUTTON)
                    .small()
                    .icon(icon)
                    .accessibility_label(label)
                    .tooltip(label)
                    .on_click(cx.listener(|this, _ev, window, cx| {
                        this.toggle_fullscreen(window, cx);
                    })),
            );
        }

        div()
            .id(format!("{prefix}-controls"))
            .test_support()
            .occlude()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .flex()
            .flex_col()
            .gap_2()
            .px_6()
            .pt_10()
            .pb_5()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(STAGE_OVERLAY_CLEAR, 0.0),
                linear_color_stop(STAGE_OVERLAY_BOTTOM, 1.0),
            ))
            .on_hover(cx.listener(|this, hovered: &bool, _window, cx| {
                this.set_controls_hovered(*hovered, cx);
            }))
            .child(row)
    }
}

/// 控制层上的按钮：深底浅字，悬停时略亮。
fn stage_button(
    id: impl Into<ElementId>,
    label: &'static str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .test_support()
        .role(Role::Button)
        .aria_label(label)
        .flex_shrink_0()
        .px_3()
        .py_1()
        .rounded_md()
        .bg(STAGE_BUTTON)
        .text_color(STAGE_FG)
        .text_size(TEXT_SM)
        .cursor_pointer()
        .hover(move |this| this.bg(STAGE_BUTTON_HOVER))
        .child(label)
        .on_click(on_click)
}

impl Render for VideoPlayerWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prefix = self.prefix();
        let state = self.video.player.read(cx).snapshot();
        let active = state.is_active(&self.video.path);
        let frame = self.video.player.read(cx).frame().filter(|_| active);
        let toggle_player = self.video.player.clone();
        let play_path = self.video.path.clone();
        let click_gate = self.video.gate.clone();
        let show_placeholder = !self.fullscreen;

        let video_area = div()
            .id(format!("{prefix}-video"))
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(move |_ev, window, cx| {
                if active {
                    toggle_player.update(cx, |player, cx| player.toggle_pause(cx));
                } else if let Some(gate) = &click_gate {
                    gate(&play_path, MediaKind::Video, window, cx);
                } else {
                    toggle_player.update(cx, |player, cx| {
                        player.play(&play_path, MediaKind::Video, cx);
                    });
                }
            })
            .child(match frame {
                Some(frame) => img(frame)
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .into_any_element(),
                None if show_placeholder => stage_placeholder(&self.video.label).into_any_element(),
                None => div().into_any_element(),
            });

        let mut stage = div()
            .id(format!("{prefix}-stage"))
            .test_support()
            .relative()
            .size_full()
            .bg(STAGE_BG)
            .overflow_hidden()
            .track_focus(&self.focus)
            .on_mouse_move(cx.listener(|this, _ev, _window, cx| this.show_controls(cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && this.fullscreen {
                    this.exit_fullscreen(window, cx);
                }
            }))
            .child(video_area);

        if self.controls_visible {
            if self.fullscreen {
                stage = stage.child(self.top_bar(cx));
            }
            stage = stage.child(self.bottom_bar(cx));
        }

        stage
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // `gpui_kit::*` 会把 GPUI 的 `#[gpui::test]` 带进来盖掉 std 的 `#[test]`。
    use core::prelude::v1::test;
    use gpui::AnyWindowHandle;
    use gpui::point;
    use gpui_kit::TestAppContext;
    use gpui_kit::test::TestWindowExt as _;
    use std::path::Path;
    use std::time::Duration;

    use super::super::video_card;
    use crate::app::rich_content::MediaUi;
    use crate::palette::Palette;

    struct VideoHarness {
        player: Entity<MediaPlayer>,
        palette: Palette,
    }

    impl Render for VideoHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let ui = MediaUi {
                dir: PathBuf::new(),
                player: self.player.clone(),
                state: self.player.read(cx).snapshot(),
                frame: self.player.read(cx).frame(),
                preview: self.player.read(cx).preview_frame(),
                stage_width: self.player.read(cx).stage_width(),
            };
            video_card(&ui, Path::new("demo.mp4"), "演示.mp4", 0, &self.palette)
        }
    }

    fn open_fullscreen(cx: &mut TestAppContext) -> (AnyWindowHandle, AnyWindowHandle) {
        cx.update(gpui_kit::init);
        let player = cx.update(|cx| cx.new(|_| MediaPlayer::new()));
        let palette = cx.update(|cx| Palette::from_cx(cx));
        let handle = cx.add_window(move |_, _| VideoHarness {
            player: player.clone(),
            palette,
        });
        let main_window: AnyWindowHandle = handle.into();

        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("media-fullscreen-0").is_some());
            window.click("media-fullscreen-0", cx);
        })
        .unwrap();
        cx.run_until_parked();

        let windows = cx.windows();
        assert_eq!(windows.len(), 2, "点击全屏后应打开独立窗口");
        let fullscreen_window = windows
            .into_iter()
            .find(|window| *window != main_window)
            .expect("找到新打开的全屏播放窗口");
        (main_window, fullscreen_window)
    }

    fn open_windowed(cx: &mut TestAppContext) -> (AnyWindowHandle, AnyWindowHandle) {
        cx.update(gpui_kit::init);
        let player = cx.update(|cx| cx.new(|_| MediaPlayer::new()));
        let palette = cx.update(|cx| Palette::from_cx(cx));
        let handle = cx.add_window(move |_, _| VideoHarness {
            player: player.clone(),
            palette,
        });
        let main_window: AnyWindowHandle = handle.into();

        cx.update_window(main_window, |_, window, cx| {
            window.render_frame(cx);
            let open = window
                .try_find("media-open-window-0")
                .expect("视频卡片应提供在新窗口打开按钮");
            let fullscreen = window
                .try_find("media-fullscreen-0")
                .expect("视频卡片应提供全屏按钮");
            assert!(open.visible(), "在新窗口打开按钮应可见");
            assert!(fullscreen.visible(), "全屏按钮应可见");
            assert_eq!(open.label(), Some("在新窗口打开"), "图标按钮应有可访问名称");
            assert_eq!(
                fullscreen.label(),
                Some("全屏"),
                "全屏图标按钮应有可访问名称"
            );
            assert!(
                open.bounds().origin.x < fullscreen.bounds().origin.x,
                "在新窗口打开按钮应位于全屏按钮左侧"
            );
            assert!(
                open.bounds().size.width >= px(20.) && open.bounds().size.height >= px(20.),
                "图标按钮应保留足够的点击区域"
            );
            window.click("media-open-window-0", cx);
        })
        .unwrap();
        cx.run_until_parked();

        let windows = cx.windows();
        assert_eq!(windows.len(), 2, "点击在新窗口打开后应打开独立窗口");
        let video_window = windows
            .into_iter()
            .find(|window| *window != main_window)
            .expect("找到新打开的视频播放窗口");
        (main_window, video_window)
    }

    /// 点击视频卡片的「全屏」应打开全屏窗口，鼠标移动后显示控制层；按 Esc 关闭，主窗口保持原状。
    #[gpui_kit::test]
    async fn fullscreen_button_opens_a_new_fullscreen_window(cx: &mut TestAppContext) {
        let (main_window, fullscreen_window) = open_fullscreen(cx);
        cx.update_window(fullscreen_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.is_fullscreen(), "新窗口应以全屏模式打开");
            let stage = window.find("fullscreen-stage");
            assert!(stage.visible(), "全屏画面应可见");
            assert_eq!(
                stage.bounds().size,
                window.viewport_size(),
                "全屏画面应铺满整个窗口"
            );
            for control in ["fullscreen-exit", "fullscreen-toggle", "seek-fullscreen"] {
                assert!(
                    window.try_find(control).is_none(),
                    "刚进入全屏时不显示控制控件：{control}"
                );
            }

            let viewport = window.viewport_size();
            window.simulate_mouse_move(point(viewport.width / 2., viewport.height / 2.), cx);
            window.render_frame(cx);
            for control in ["fullscreen-exit", "fullscreen-toggle", "seek-fullscreen"] {
                assert!(
                    window.try_find(control).is_some(),
                    "鼠标移动后应显示控制控件：{control}"
                );
            }

            window.click("fullscreen-stage", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 2, "点击画面不应关闭全屏窗口");

        cx.update_window(fullscreen_window, |_, window, cx| {
            window.press("escape", cx);
        })
        .unwrap();
        cx.run_until_parked();

        assert_eq!(cx.windows().len(), 1, "按 Esc 后应关闭新窗口");
        cx.update_window(main_window, |_, window, _| {
            assert!(!window.is_fullscreen(), "主窗口不应跟着进入全屏");
        })
        .unwrap();
    }

    /// 全屏窗口里鼠标移动会唤出控制层，停住后自动收起；停在控制条上时保持显示。
    #[gpui_kit::test]
    async fn controls_show_on_mouse_move_and_hide_when_idle(cx: &mut TestAppContext) {
        let (_, fullscreen_window) = open_fullscreen(cx);

        let (center, bar_center) = cx
            .update_window(fullscreen_window, |_, window, cx| {
                window.render_frame(cx);
                let viewport = window.viewport_size();
                let center = point(viewport.width / 2., viewport.height / 2.);

                window.simulate_mouse_move(center, cx);
                window.render_frame(cx);
                assert!(
                    window.try_find("fullscreen-exit").is_some(),
                    "鼠标移动后应显示控制层"
                );

                let bar = window.find("fullscreen-controls");
                (center, bar.bounds().center())
            })
            .unwrap();

        cx.executor()
            .advance_clock(CONTROLS_HIDE_DELAY + Duration::from_millis(10));
        cx.run_until_parked();
        cx.update_window(fullscreen_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("fullscreen-exit").is_none(),
                "鼠标空闲后控制层应自动收起"
            );

            window.simulate_mouse_move(center, cx);
            window.render_frame(cx);
            assert!(
                window.try_find("fullscreen-exit").is_some(),
                "再次移动鼠标应重新显示控制层"
            );

            window.simulate_mouse_move(bar_center, cx);
            window.render_frame(cx);
        })
        .unwrap();

        cx.executor()
            .advance_clock(CONTROLS_HIDE_DELAY + Duration::from_millis(10));
        cx.run_until_parked();
        cx.update_window(fullscreen_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("fullscreen-exit").is_some(),
                "鼠标停在控制条上时控制层不应收起"
            );

            window.simulate_mouse_move(center, cx);
            window.render_frame(cx);
        })
        .unwrap();

        cx.executor()
            .advance_clock(CONTROLS_HIDE_DELAY + Duration::from_millis(10));
        cx.run_until_parked();
        cx.update_window(fullscreen_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("fullscreen-exit").is_none(),
                "鼠标离开控制条后控制层应自动收起"
            );
        })
        .unwrap();
    }

    /// 全屏窗口获得焦点后，按 `Esc` 应关闭窗口。
    #[gpui_kit::test]
    async fn escape_closes_fullscreen_window(cx: &mut TestAppContext) {
        let (_, fullscreen_window) = open_fullscreen(cx);
        cx.update_window(fullscreen_window, |_, window, cx| {
            window.render_frame(cx);
            window.press("escape", cx);
        })
        .unwrap();
        cx.run_until_parked();

        assert_eq!(cx.windows().len(), 1, "按 Esc 后应关闭全屏窗口");
    }

    /// 点击「在新窗口打开」应打开普通窗口（非全屏），控制层初始可见、空闲后收起；
    /// 鼠标移动重新显示控制层，按 `Esc` 不关闭普通窗口。
    #[gpui_kit::test]
    async fn open_in_window_button_opens_a_windowed_player(cx: &mut TestAppContext) {
        let (main_window, video_window) = open_windowed(cx);
        cx.update_window(video_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(!window.is_fullscreen(), "普通新窗口不应进入系统全屏");
            assert!(
                window.try_find("video-window-stage").is_some(),
                "新窗口应显示视频舞台"
            );
            assert!(
                window.try_find("video-window-controls").is_some(),
                "普通新窗口打开时应显示控制层"
            );
            assert!(
                window.try_find("video-window-toggle").is_some(),
                "普通新窗口应提供播放控制"
            );
            assert!(
                window.try_find("fullscreen-stage").is_none(),
                "普通新窗口不应使用全屏舞台"
            );

            let viewport = window.viewport_size();
            window.simulate_mouse_move(point(viewport.width / 2., viewport.height / 2.), cx);
            window.render_frame(cx);
        })
        .unwrap();

        cx.executor()
            .advance_clock(CONTROLS_HIDE_DELAY + Duration::from_millis(10));
        cx.run_until_parked();
        cx.update_window(video_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("video-window-controls").is_none(),
                "鼠标空闲后普通窗口控制层应自动收起"
            );

            let viewport = window.viewport_size();
            window.simulate_mouse_move(point(viewport.width / 2., viewport.height / 2.), cx);
            window.render_frame(cx);
            assert!(
                window.try_find("video-window-controls").is_some(),
                "移动鼠标后普通窗口控制层应重新显示"
            );

            window.press("escape", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 2, "普通新窗口按 Esc 不应关闭");
        cx.update_window(main_window, |_, window, _| {
            assert!(!window.is_fullscreen(), "主窗口不应进入全屏");
        })
        .unwrap();
    }

    /// 普通播放窗口控制条右侧的全屏图标按钮应在当前窗口原地切换全屏，
    /// 不额外打开窗口；再次点击、顶部退出按钮与 Esc 都能回到普通窗口。
    #[gpui_kit::test]
    async fn windowed_fullscreen_button_toggles_the_current_window(cx: &mut TestAppContext) {
        let (_, video_window) = open_windowed(cx);
        cx.update_window(video_window, |_, window, cx| {
            window.render_frame(cx);
            let controls = window.find("video-window-controls");
            let button = window
                .try_find("video-window-fullscreen")
                .expect("普通播放窗口应提供全屏按钮");
            assert!(button.visible(), "全屏按钮应可见");
            assert_eq!(button.label(), Some("全屏"), "全屏图标按钮应有可访问名称");
            assert!(
                button.bounds().origin.x
                    > controls.bounds().origin.x + controls.bounds().size.width * 0.75,
                "全屏按钮应位于控制条最右侧"
            );

            window.click("video-window-fullscreen", cx);
            window.render_frame(cx);
            assert!(window.is_fullscreen(), "点击全屏图标应让当前窗口进入全屏");
            assert!(
                window.try_find("video-window-top-bar").is_some(),
                "进入全屏后应显示顶部文件名与退出全屏"
            );
            assert_eq!(
                window.find("video-window-fullscreen").label(),
                Some("退出全屏"),
                "进入全屏后底部按钮应切换为退出全屏"
            );
            assert_eq!(
                window.find("video-window-exit").label(),
                Some("退出全屏"),
                "顶部退出全屏按钮应有可访问名称"
            );

            window.click("video-window-fullscreen", cx);
            window.render_frame(cx);
            assert!(!window.is_fullscreen(), "再次点击全屏图标应退出全屏");
            assert!(
                window.try_find("video-window-top-bar").is_none(),
                "退出全屏后应隐藏顶部退出栏"
            );
            assert_eq!(
                window.find("video-window-fullscreen").label(),
                Some("全屏"),
                "退出全屏后按钮应恢复为全屏"
            );

            window.click("video-window-fullscreen", cx);
            window.render_frame(cx);
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(!window.is_fullscreen(), "按 Esc 应退出全屏");
            assert!(
                window.try_find("video-window-controls").is_some(),
                "退出全屏后控制条仍应可见"
            );

            window.click("video-window-fullscreen", cx);
            window.render_frame(cx);
            window.click("video-window-exit", cx);
            window.render_frame(cx);
            assert!(!window.is_fullscreen(), "点击顶部退出全屏应回到普通窗口");
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 2, "切换全屏不应打开或关闭窗口");
    }
}
