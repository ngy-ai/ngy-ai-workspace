//! 应用内媒体播放：音频用 rodio 输出，视频用 ffmpeg 抽帧后在 gpui 里自绘。
//!
//! 同一时刻只播一条：开始新播放会先停掉旧的。播放器实体挂在备注对话框上，
//! 卡片按 `PlaybackState` 决定显示「播放」还是「暂停 / 停止 + 进度」；
//! 视频还会把当前帧交给卡片渲染。

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::time::Duration;

use gpui_kit::*;
use rodio::{ChannelCount, SampleRate, Source};

use crate::model::MediaKind;

/// 音频播放时刷新进度的间隔。
const AUDIO_TICK: Duration = Duration::from_millis(200);
/// 视频播放时取帧的间隔。
const VIDEO_TICK: Duration = Duration::from_millis(50);
/// 视频抽帧率，降低解码与上传开销。
const VIDEO_FPS: u32 = 20;
/// 视频抽帧宽度（预览栏较窄，480 已足够）。
const VIDEO_WIDTH: u32 = 480;
/// 拖动进度条时预览帧的宽高（16:9，不足处补黑边）。
const PREVIEW_WIDTH: u32 = 320;
const PREVIEW_HEIGHT: u32 = 180;

/// 播放器状态快照：哪条媒体在播、进度、总时长、是否暂停。
#[derive(Clone, Default)]
pub(crate) struct PlaybackState {
    /// 正在播放的文件路径；`None` 表示空闲。
    pub(crate) path: Option<PathBuf>,
    /// 已播放时长。
    pub(crate) position: Duration,
    /// 总时长；解码器给不出时为 `None`。
    pub(crate) duration: Option<Duration>,
    /// 是否已暂停。
    pub(crate) paused: bool,
    /// 正在拖动进度条时的目标位置；松手后清空。
    pub(crate) seeking: Option<Duration>,
    /// 画面的宽高比（宽 ÷ 高）；音频或还没量到时为 `None`。
    pub(crate) aspect: Option<f32>,
}

impl PlaybackState {
    /// 指定的文件是否正在（或暂停在）本播放器中。
    #[must_use]
    pub(crate) fn is_active(&self, path: &Path) -> bool {
        self.path.as_deref() == Some(path)
    }

    /// 进度条与时间该显示的位置：拖动时跟着手指，否则是真实进度。
    #[must_use]
    pub(crate) fn display_position(&self) -> Duration {
        self.seeking.unwrap_or(self.position)
    }
}

/// 把进度条上的比例换算成播放位置；时长未知时不能定位，越界时夹紧。
#[must_use]
pub(crate) fn seek_target(ratio: f32, duration: Option<Duration>) -> Option<Duration> {
    let total = duration?;
    Some(Duration::from_secs_f32(
        total.as_secs_f32() * ratio.clamp(0.0, 1.0),
    ))
}

/// 把时长格式化为 `分:秒`，未知时长显示 `--:--`。
#[must_use]
pub(crate) fn format_time(value: Duration) -> String {
    let total = value.as_secs();
    format!("{}:{:02}", total / 60, total % 60)
}

/// 媒体播放器实体。
pub(crate) struct MediaPlayer {
    session: Option<Session>,
    state: PlaybackState,
    frame: Option<Arc<RenderImage>>,
    /// 拖动进度条时按目标位置解码的单帧预览。
    preview: Option<Arc<RenderImage>>,
    /// 是否已有一帧预览在解码，避免拖动时堆请求。
    preview_pending: bool,
    /// 视频舞台的可用宽度（界面量出来的）；`None` 表示还没量到。
    stage_width: Option<Pixels>,
    error: Option<String>,
}

/// 当前播放会话：音频或视频。
enum Session {
    Audio(Box<AudioSession>),
    Video(Box<VideoSession>),
}

/// 一次音频播放：输出设备必须比播放器活得久，所以两者一起持有。
pub(crate) struct AudioSession {
    player: rodio::Player,
    /// 仅用于保持音频输出流存活，停止时靠丢弃它。
    _device: rodio::MixerDeviceSink,
}

/// 一次视频播放：ffmpeg 抽帧线程 + 可选音轨播放。
pub(crate) struct VideoSession {
    frames: Receiver<Vec<u8>>,
    video: Child,
    audio_child: Option<Child>,
    audio: Option<rodio::Player>,
    /// 仅用于保持音频输出流存活。
    _device: Option<rodio::MixerDeviceSink>,
    width: u32,
    height: u32,
    /// 已显示的帧数，用于推算播放进度。
    shown: u64,
}

impl Drop for VideoSession {
    fn drop(&mut self) {
        let _ = self.video.kill();
        let _ = self.video.wait();
        if let Some(mut child) = self.audio_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl MediaPlayer {
    /// 创建空闲播放器。
    pub(crate) fn new() -> Self {
        Self {
            session: None,
            state: PlaybackState::default(),
            frame: None,
            preview: None,
            preview_pending: false,
            stage_width: None,
            error: None,
        }
    }

    /// 视频舞台的可用宽度；`None` 表示界面还没量到。
    #[must_use]
    pub(crate) fn stage_width(&self) -> Option<Pixels> {
        self.stage_width
    }

    /// 记下舞台可用宽度：只有真的变了才通知，免得布局反复重画。
    pub(crate) fn set_stage_width(&mut self, width: Pixels, cx: &mut Context<Self>) {
        let width = Some(width);
        if self.stage_width == width {
            return;
        }
        self.stage_width = width;
        cx.notify();
    }

    /// 最近的播放错误（打不开文件、没有音频设备、缺少 ffmpeg 等）。
    #[must_use]
    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// 当前状态快照，供渲染读取。
    #[must_use]
    pub(crate) fn snapshot(&self) -> PlaybackState {
        self.state.clone()
    }

    /// 视频当前帧，供卡片自绘。
    #[must_use]
    pub(crate) fn frame(&self) -> Option<Arc<RenderImage>> {
        self.frame.clone()
    }

    /// 拖动进度条时，目标位置附近的一帧；没有（音频或还没解码好）时为 `None`。
    #[must_use]
    pub(crate) fn preview_frame(&self) -> Option<Arc<RenderImage>> {
        self.preview.clone()
    }

    /// 开始拖动进度条：记录目标位置，并异步解码那里的画面做预览。
    pub(crate) fn begin_seek(&mut self, target: Duration, cx: &mut Context<Self>) {
        self.move_seek(target, cx);
    }

    /// 拖动中：更新目标位置，解码请求一次只在飞一个。
    pub(crate) fn move_seek(&mut self, target: Duration, cx: &mut Context<Self>) {
        if self.session.is_none() {
            return;
        }
        self.state.seeking = Some(target);
        if !self.preview_pending
            && let Some(path) = self.state.path.clone()
        {
            self.preview_pending = true;
            let executor = cx.background_executor().clone();
            cx.spawn(async move |this, cx| {
                let frame = executor
                    .spawn(async move { grab_preview(&path, target) })
                    .await;
                this.update(cx, |this, cx| {
                    this.preview_pending = false;
                    if let Some(frame) = frame {
                        this.preview = Some(Arc::new(RenderImage::new(vec![frame])));
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    /// 松手：跳到目标位置，清掉拖动状态与预览。
    pub(crate) fn commit_seek(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.state.seeking.take() else {
            return;
        };
        self.preview = None;
        self.seek_to(target);
        cx.notify();
    }

    /// 定位到指定位置：音频走 sink 的 seek，视频重建抽帧与音轨两条管道。
    fn seek_to(&mut self, target: Duration) {
        let Some(path) = self.state.path.clone() else {
            return;
        };
        match self.session.take() {
            Some(Session::Audio(audio)) => {
                if audio.player.try_seek(target).is_err() {
                    self.error = Some("这条音频不支持定位".to_owned());
                    self.state.paused = true;
                }
                self.state.position = target;
                self.session = Some(Session::Audio(audio));
            }
            Some(Session::Video(video)) => {
                let paused = self.state.paused;
                drop(video);
                match Self::open_video_at(&path, target) {
                    Ok((mut session, duration)) => {
                        if paused && let Some(player) = &session.audio {
                            player.pause();
                        }
                        session.shown = video_frame_index(target);
                        self.state.position = target;
                        self.state.duration = duration.or(self.state.duration);
                        self.session = Some(Session::Video(Box::new(session)));
                    }
                    Err(error) => {
                        self.error = Some(error);
                        self.state = PlaybackState::default();
                        self.frame = None;
                    }
                }
            }
            None => {}
        }
    }

    /// 播放一个本地媒体文件，替换掉正在播放的内容。
    pub(crate) fn play(&mut self, path: &Path, kind: MediaKind, cx: &mut Context<Self>) {
        self.halt();
        let opened = match kind {
            MediaKind::Video => Self::open_video_at(path, Duration::ZERO)
                .map(|(session, duration)| (Session::Video(Box::new(session)), duration)),
            MediaKind::Audio | MediaKind::Image => Self::open_audio(path)
                .map(|(session, duration)| (Session::Audio(Box::new(session)), duration)),
        };
        match opened {
            Ok((session, duration)) => {
                let tick = if matches!(session, Session::Video(_)) {
                    VIDEO_TICK
                } else {
                    AUDIO_TICK
                };
                let aspect = match &session {
                    Session::Video(video) => Some(video.width as f32 / video.height as f32),
                    Session::Audio(_) => None,
                };
                self.state = PlaybackState {
                    path: Some(path.to_path_buf()),
                    position: Duration::ZERO,
                    duration,
                    paused: false,
                    seeking: None,
                    aspect,
                };
                self.session = Some(session);
                self.error = None;
                self.spawn_ticker(tick, cx);
            }
            Err(error) => {
                self.error = Some(error);
                self.state = PlaybackState::default();
            }
        }
        cx.notify();
    }

    /// 暂停 / 继续当前播放。
    pub(crate) fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        let Some(session) = &self.session else {
            return;
        };
        match session {
            Session::Audio(session) => {
                if self.state.paused {
                    session.player.play();
                } else {
                    session.player.pause();
                }
            }
            Session::Video(session) => {
                if let Some(player) = &session.audio {
                    if self.state.paused {
                        player.play();
                    } else {
                        player.pause();
                    }
                }
            }
        }
        self.state.paused = !self.state.paused;
        cx.notify();
    }

    /// 停止播放并清空状态。
    pub(crate) fn stop(&mut self, cx: &mut Context<Self>) {
        self.halt();
        cx.notify();
    }

    fn halt(&mut self) {
        self.session = None;
        self.frame = None;
        self.preview = None;
        self.state = PlaybackState::default();
    }

    fn open_audio(path: &Path) -> Result<(AudioSession, Option<Duration>), String> {
        let file = std::fs::File::open(path).map_err(|error| format!("打开音频失败：{error}"))?;
        let decoder = rodio::Decoder::try_from(file)
            .map_err(|error| format!("解码音频失败（{error}），请确认格式受支持"))?;
        let duration = decoder.total_duration();
        let (device, player) = Self::open_output()?;
        player.append(decoder);
        Ok((
            AudioSession {
                player,
                _device: device,
            },
            duration,
        ))
    }

    fn open_output() -> Result<(rodio::MixerDeviceSink, rodio::Player), String> {
        let mut device = rodio::DeviceSinkBuilder::open_default_sink()
            .map_err(|error| format!("打开音频设备失败：{error}"))?;
        device.log_on_drop(false);
        let player = rodio::Player::connect_new(device.mixer());
        Ok((device, player))
    }

    /// 从 `start` 开始打开视频：`-ss` 前置让 ffmpeg 快速跳到目标附近再解码。
    fn open_video_at(
        path: &Path,
        start: Duration,
    ) -> Result<(VideoSession, Option<Duration>), String> {
        let ffmpeg = ffmpeg_program();
        let info = probe(path)?;
        let height = ((info.height as f32 * VIDEO_WIDTH as f32 / info.width as f32).round() as u32)
            .max(2)
            & !1;
        let seek = format!("{:.3}", start.as_secs_f64());
        let mut video = Command::new(&ffmpeg)
            .args(["-v", "error", "-ss", &seek, "-i"])
            .arg(path)
            .args([
                "-an",
                "-vf",
                &format!("scale={VIDEO_WIDTH}:{height}"),
                "-r",
                &VIDEO_FPS.to_string(),
                "-f",
                "rawvideo",
                "-pix_fmt",
                "bgra",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("启动 ffmpeg 解码失败：{error}"))?;
        let stdout = video
            .stdout
            .take()
            .ok_or_else(|| "无法读取 ffmpeg 输出".to_owned())?;
        let (tx, frames) = sync_channel::<Vec<u8>>(1);
        let frame_bytes = VIDEO_WIDTH as usize * height as usize * 4;
        std::thread::spawn(move || {
            let mut stdout = stdout;
            loop {
                let mut buffer = vec![0u8; frame_bytes];
                if stdout.read_exact(&mut buffer).is_err() {
                    break;
                }
                if tx.send(buffer).is_err() {
                    break;
                }
            }
        });

        let mut audio_child = Command::new(&ffmpeg)
            .args(["-v", "error", "-ss", &seek, "-i"])
            .arg(path)
            .args(["-vn", "-f", "f32le", "-ac", "2", "-ar", "48000", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("启动 ffmpeg 音频解码失败：{error}"))?;
        let (device, audio) = match audio_child.stdout.take() {
            Some(stdout) => match Self::open_output() {
                Ok((device, player)) => {
                    player.append(PipeAudio::new(stdout));
                    (Some(device), Some(player))
                }
                Err(error) => {
                    tracing::warn!("{error}，本次视频将静音播放");
                    (None, None)
                }
            },
            None => (None, None),
        };

        Ok((
            VideoSession {
                frames,
                video,
                audio_child: Some(audio_child),
                audio,
                _device: device,
                width: VIDEO_WIDTH,
                height,
                shown: video_frame_index(start),
            },
            info.duration,
        ))
    }

    /// 按给定间隔推进播放状态，播完自动回到空闲。
    fn spawn_ticker(&self, interval: Duration, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(interval).await;
                let keep_going = this
                    .update(cx, |this, cx| {
                        let keep_going = this.tick();
                        cx.notify();
                        keep_going
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn tick(&mut self) -> bool {
        let Some(mut session) = self.session.take() else {
            return false;
        };
        let keep_going = match &mut session {
            Session::Audio(audio) => {
                if audio.player.empty() {
                    self.state = PlaybackState::default();
                    false
                } else {
                    self.state.position = audio.player.get_pos();
                    true
                }
            }
            Session::Video(video) => {
                if self.state.paused {
                    true
                } else {
                    match video.frames.try_recv() {
                        Ok(buffer) => {
                            if let Some(frame) = make_frame(&buffer, video.width, video.height) {
                                self.frame = Some(Arc::new(RenderImage::new(vec![frame])));
                            }
                            video.shown += 1;
                            self.state.position =
                                Duration::from_millis(video.shown * 1000 / u64::from(VIDEO_FPS));
                            true
                        }
                        Err(TryRecvError::Empty) => true,
                        Err(TryRecvError::Disconnected) => {
                            self.state = PlaybackState::default();
                            self.frame = None;
                            false
                        }
                    }
                }
            }
        };
        if keep_going {
            self.session = Some(session);
        }
        keep_going
    }
}

/// 从 `start` 起播时已播过的帧数：进度由「帧序号 ÷ 帧率」推算，要用它作基准。
fn video_frame_index(start: Duration) -> u64 {
    u64::try_from(start.as_millis()).unwrap_or(u64::MAX) * u64::from(VIDEO_FPS) / 1000
}

/// 解码 `at` 秒处的一帧做拖动预览：固定输出尺寸并补黑边，省掉再查一次宽高。
fn grab_preview(path: &Path, at: Duration) -> Option<image::Frame> {
    let filter = format!(
        "scale={PREVIEW_WIDTH}:{PREVIEW_HEIGHT}:force_original_aspect_ratio=decrease,\
         pad={PREVIEW_WIDTH}:{PREVIEW_HEIGHT}:(ow-iw)/2:(oh-ih)/2"
    );
    let output = Command::new(ffmpeg_program())
        .args([
            "-v",
            "error",
            "-ss",
            &format!("{:.3}", at.as_secs_f64()),
            "-i",
        ])
        .arg(path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            &filter,
            "-f",
            "rawvideo",
            "-pix_fmt",
            "bgra",
            "-",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    make_frame(&output.stdout, PREVIEW_WIDTH, PREVIEW_HEIGHT)
}

/// ffmpeg 抽出的 BGRA 帧转成 gpui 可渲染的图像。
fn make_frame(buffer: &[u8], width: u32, height: u32) -> Option<image::Frame> {
    let expected = width as usize * height as usize * 4;
    if buffer.len() < expected {
        return None;
    }
    let rgba = image::RgbaImage::from_raw(width, height, buffer[..expected].to_vec())?;
    Some(image::Frame::new(rgba))
}

/// 在程序目录下找随包分发的工具：直接放同目录，或放在 `ffmpeg/` 子目录。
fn locate_tool(dir: &Path, name: &str) -> Option<PathBuf> {
    [dir.join(name), dir.join("ffmpeg").join(name)]
        .into_iter()
        .find(|candidate| candidate.is_file())
}

/// 可执行文件所在目录，用于定位随包分发的 ffmpeg。
fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(Path::to_path_buf)
}

/// ffmpeg 可执行文件：`NGY_FFMPEG` 覆盖 > 程序目录随包 > PATH。
fn ffmpeg_program() -> PathBuf {
    if let Some(path) = std::env::var_os("NGY_FFMPEG") {
        return PathBuf::from(path);
    }
    if let Some(dir) = exe_dir()
        && let Some(found) = locate_tool(&dir, "ffmpeg.exe")
    {
        return found;
    }
    PathBuf::from("ffmpeg")
}

/// ffprobe 可执行文件：与 ffmpeg 同目录优先（`NGY_FFMPEG` 或随包），否则用 PATH。
fn ffprobe_program() -> PathBuf {
    if let Some(path) = std::env::var_os("NGY_FFMPEG") {
        let probe = Path::new(&path).with_file_name("ffprobe.exe");
        if probe.is_file() {
            return probe;
        }
    }
    if let Some(dir) = exe_dir()
        && let Some(found) = locate_tool(&dir, "ffprobe.exe")
    {
        return found;
    }
    PathBuf::from("ffprobe")
}

/// 视频基础信息：原始宽高、帧率与时长。
struct VideoInfo {
    width: u32,
    height: u32,
    duration: Option<Duration>,
}

fn probe(path: &Path) -> Result<VideoInfo, String> {
    let ffprobe = ffprobe_program();
    let output = Command::new(&ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "default=nw=1:nk=1",
        ])
        .arg(path)
        .output()
        .map_err(|_| {
            "未找到 ffmpeg：请把 ffmpeg.exe 与 ffprobe.exe 放进程序目录的 ffmpeg 文件夹，\
             或安装 ffmpeg 并加入 PATH，或用环境变量 NGY_FFMPEG 指向 ffmpeg.exe"
                .to_owned()
        })?;
    if !output.status.success() {
        return Err("这个视频无法解码，请确认文件完整且格式受 ffmpeg 支持".to_owned());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines = text.lines();
    let width = lines
        .next()
        .and_then(|line| line.trim().parse().ok())
        .ok_or_else(|| "读取视频宽高失败".to_owned())?;
    let height = lines
        .next()
        .and_then(|line| line.trim().parse().ok())
        .ok_or_else(|| "读取视频宽高失败".to_owned())?;
    let duration = Command::new(&ffprobe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=nw=1:nk=1",
        ])
        .arg(path)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| {
            String::from_utf8_lossy(&output.stdout)
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|seconds| *seconds > 0.0)
                .map(Duration::from_secs_f64)
        });
    Ok(VideoInfo {
        width,
        height,
        duration,
    })
}

/// 把 ffmpeg 的 f32le 管道直接当作 rodio 音源。
struct PipeAudio {
    reader: std::process::ChildStdout,
    buffer: Vec<u8>,
    offset: usize,
    done: bool,
}

impl PipeAudio {
    fn new(reader: std::process::ChildStdout) -> Self {
        Self {
            reader,
            buffer: Vec::new(),
            offset: 0,
            done: false,
        }
    }

    /// 缓冲不足一个采样时再向管道要 32 KiB。
    fn refill(&mut self) -> bool {
        if self.done {
            return false;
        }
        let mut fresh = vec![0u8; 32 * 1024];
        match self.reader.read(&mut fresh) {
            Ok(0) | Err(_) => {
                self.done = true;
                false
            }
            Ok(read) => {
                fresh.truncate(read);
                self.buffer = fresh;
                self.offset = 0;
                true
            }
        }
    }
}

impl Iterator for PipeAudio {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        while self.offset + 4 > self.buffer.len() {
            if !self.refill() {
                return None;
            }
        }
        let bytes = [
            self.buffer[self.offset],
            self.buffer[self.offset + 1],
            self.buffer[self.offset + 2],
            self.buffer[self.offset + 3],
        ];
        self.offset += 4;
        Some(f32::from_le_bytes(bytes))
    }
}

impl Source for PipeAudio {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).expect("双声道")
    }

    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(48_000).expect("48kHz 采样率")
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{PlaybackState, format_time, locate_tool, make_frame, seek_target};

    #[test]
    fn seek_target_clamps_ratio_into_duration() {
        let duration = Some(Duration::from_secs(100));
        assert_eq!(seek_target(0.0, duration), Some(Duration::ZERO));
        assert_eq!(seek_target(0.5, duration), Some(Duration::from_secs(50)));
        assert_eq!(
            seek_target(2.0, duration),
            Some(Duration::from_secs(100)),
            "拖到最右应停在结尾"
        );
        assert_eq!(seek_target(-1.0, duration), Some(Duration::ZERO));
        assert_eq!(seek_target(0.5, None), None, "时长未知时不能拖动");
    }

    #[test]
    fn display_position_prefers_the_drag_target() {
        let mut state = PlaybackState {
            position: Duration::from_secs(5),
            ..PlaybackState::default()
        };
        assert_eq!(state.display_position(), Duration::from_secs(5));
        state.seeking = Some(Duration::from_secs(30));
        assert_eq!(state.display_position(), Duration::from_secs(30));
    }

    #[test]
    fn format_time_pads_seconds() {
        assert_eq!(format_time(Duration::ZERO), "0:00");
        assert_eq!(format_time(Duration::from_secs(65)), "1:05");
        assert_eq!(format_time(Duration::from_secs(600)), "10:00");
    }

    #[test]
    fn make_frame_rejects_short_buffers() {
        assert!(make_frame(&[0; 16], 4, 4).is_none());
        assert!(make_frame(&[0; 64], 4, 4).is_some());
    }

    #[test]
    fn locate_tool_prefers_program_dir_then_ffmpeg_subdir() {
        let dir = std::env::temp_dir().join(format!(
            "ngy-min-action-tools-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ffmpeg")).expect("创建测试目录");

        assert!(
            locate_tool(&dir, "ffmpeg.exe").is_none(),
            "两个位置都没有时不应误报"
        );

        std::fs::write(dir.join("ffmpeg").join("ffmpeg.exe"), b"stub").expect("写入子目录占位");
        assert_eq!(
            locate_tool(&dir, "ffmpeg.exe"),
            Some(dir.join("ffmpeg").join("ffmpeg.exe")),
            "应识别随包的 ffmpeg/ 子目录"
        );

        std::fs::write(dir.join("ffmpeg.exe"), b"stub").expect("写入同目录占位");
        assert_eq!(
            locate_tool(&dir, "ffmpeg.exe"),
            Some(dir.join("ffmpeg.exe")),
            "同目录优先于子目录"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
