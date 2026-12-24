//! 可复用的音频 / 视频播放器卡片。
//!
//! 备注阅读视图与 S3 预览共用同一套 `MediaPlayer` 与卡片布局：
//! 音频是播放器式的一行标题 + 进度条，视频是「舞台 + 控制条」，都支持播放、
//! 暂停、停止与拖动进度。调用方只需提供本地文件路径与展示名称。

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::*;

use crate::model::MediaKind;
use crate::palette::Palette;

use super::media_player::MediaPlayer;
use super::media_view;
use super::rich_content::MediaUi;

/// 播放前的拦截回调。
///
/// S3 浏览页对尚未下载的大文件把“点击播放”转成按需下载：卡片照常显示，
/// 真正开始播放前先调用这个回调；普通附件 / 备注场景不传，直接播放。
pub type PlayGate = Rc<dyn Fn(&Path, MediaKind, &mut Window, &mut App)>;

/// 音频 / 视频播放器卡片控制器。
///
/// 页面创建一个实例并长期持有；切换预览对象时可调用 [`Self::stop`] 停掉上一条。
/// 播放状态变化会通过 GPUI 实体通知自动刷新。
pub struct MediaPreview {
    player: Entity<MediaPlayer>,
}

impl MediaPreview {
    /// 创建空闲播放器。
    pub fn new(cx: &mut Context<Self>) -> Self {
        let player = cx.new(|_| MediaPlayer::new());
        cx.observe(&player, |_, _, cx| cx.notify()).detach();
        Self { player }
    }

    /// 停止当前播放并回到空闲状态。
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.player.update(cx, |player, cx| player.stop(cx));
    }

    /// 播放指定文件（供延迟下载完成后自动起播）。
    pub fn play(&mut self, path: &Path, kind: MediaKind, cx: &mut Context<Self>) {
        self.player
            .update(cx, |player, cx| player.play(path, kind, cx));
    }

    /// 音频播放器卡片。
    pub fn audio_card(&self, path: &Path, label: &str, index: usize, cx: &App) -> AnyElement {
        let palette = Palette::from_cx(cx);
        media_view::audio_card(&self.ui(cx), path, label, index, &palette)
    }

    /// 带播放拦截的音频播放器卡片。
    pub fn audio_card_with_gate(
        &self,
        path: &Path,
        label: &str,
        index: usize,
        gate: Option<PlayGate>,
        cx: &App,
    ) -> AnyElement {
        let palette = Palette::from_cx(cx);
        media_view::audio_card_with_gate(&self.ui(cx), path, label, index, &palette, gate)
    }

    /// 视频播放器卡片（舞台 + 控制条 + 新窗口 / 全屏）。
    pub fn video_card(&self, path: &Path, label: &str, index: usize, cx: &App) -> AnyElement {
        let palette = Palette::from_cx(cx);
        media_view::video_card(&self.ui(cx), path, label, index, &palette)
    }

    /// 带播放拦截的视频播放器卡片。
    pub fn video_card_with_gate(
        &self,
        path: &Path,
        label: &str,
        index: usize,
        gate: Option<PlayGate>,
        cx: &App,
    ) -> AnyElement {
        let palette = Palette::from_cx(cx);
        media_view::video_card_with_gate(&self.ui(cx), path, label, index, &palette, gate)
    }

    fn ui(&self, cx: &App) -> MediaUi {
        let player = self.player.read(cx);
        MediaUi {
            // 音频 / 视频卡片直接使用传入的本地路径，不依赖附件目录。
            dir: PathBuf::new(),
            player: self.player.clone(),
            state: player.snapshot(),
            frame: player.frame(),
            preview: player.preview_frame(),
            stage_width: player.stage_width(),
        }
    }
}
