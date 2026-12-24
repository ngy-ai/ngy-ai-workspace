//! 富文本内容渲染：链接、强调、标题、列表与音频/视频引用。
//!
//! 纯解析逻辑（`parse_document` / `parse_inline` / `extract_links`）不依赖 GPU，
//! 可在单元测试中验证；`render_document` 把解析结果渲染为真实元素。
//!
//! 备注与任务内容共用同一套轻量语法：
//!
//! - 行内：`**加粗**`、`*斜体*`、`` `代码` ``、`[文字](地址)` 与裸 `http(s)://` 地址；
//! - 块级：`# 标题`、`- 列表项`、`> 引用`，空行分段；
//! - 媒体：独占一行的 `!audio[原名](文件名)`、`!video[原名](文件名)`、
//!   `!image[原名](文件名)`。文件名由程序生成，渲染时按附件目录拼绝对路径；
//!   给了播放器上下文时卡片带「播放 / 暂停 / 停止」与进度，音频在应用内播放。

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use gpui::{App, Bounds, Window, canvas, px};
use gpui_kit::*;

use crate::model::MediaKind;
use crate::palette::Palette;

use super::media_player::{MediaPlayer, PlaybackState};
use super::media_view;
use super::style::{TEXT_MD, TEXT_SM, heading_size};

/// 还没量到内容区宽度时，图片最多按这个宽度排。
const THUMB_FALLBACK_WIDTH: Pixels = px(320.);
/// 读不到图片尺寸时的兜底高度（宽度用上面的兜底宽度）。
const THUMB_HEIGHT: Pixels = px(220.);

/// 图片显示尺寸：超宽就缩到可用宽度、高度按原比例；小图保持原始尺寸不放大。
fn image_box(size: (u32, u32), available: Pixels) -> (Pixels, Pixels) {
    let image_width = size.0.max(1) as f32;
    let image_height = size.1.max(1) as f32;
    let limit = if available > px(0.) {
        available
    } else {
        THUMB_FALLBACK_WIDTH
    };
    let width = image_width.min(f32::from(limit));
    (px(width), px(width * image_height / image_width))
}

/// 图片原始像素尺寸（只读文件头）：读一次就缓存，避免每帧都开文件。
fn image_size(path: &Path) -> Option<(u32, u32)> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (u32, u32)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(cache) = cache.lock()
        && let Some(size) = cache.get(path)
    {
        return Some(*size);
    }
    let size = image::image_dimensions(path).ok()?;
    if let Ok(mut cache) = cache.lock() {
        cache.insert(path.to_path_buf(), size);
    }
    Some(size)
}

/// 媒体卡片可交互所需的上下文：附件目录、播放器实体与当前播放状态。
#[derive(Clone)]
pub(crate) struct MediaUi {
    /// 附件目录（`<data_dir>/attachments/<action id>`）。
    pub(crate) dir: PathBuf,
    /// 播放器实体，卡片按钮通过它发起播放 / 暂停 / 停止。
    pub(crate) player: Entity<MediaPlayer>,
    /// 渲染时的播放状态快照。
    pub(crate) state: PlaybackState,
    /// 正在播放的视频帧（仅视频播放时有值）。
    pub(crate) frame: Option<Arc<RenderImage>>,
    /// 拖动进度条时目标位置的缩略帧（拖动视频时有值）。
    pub(crate) preview: Option<Arc<RenderImage>>,
    /// 视频舞台的可用宽度（界面量出来的）；`None` 表示还没量到。
    pub(crate) stage_width: Option<Pixels>,
}

/// 一段被识别出的链接。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichLink {
    /// 展示文字：markdown 标签，或裸链接本身。
    pub label: String,
    /// 链接地址（已含协议）。
    pub url: String,
}

/// 行内片段样式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineStyle {
    /// 无强调。
    Plain,
    /// 加粗。
    Bold,
    /// 斜体。
    Italic,
    /// 行内代码。
    Code,
}

/// 行内片段：带样式的文字或可点击链接。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RichSpan {
    /// 带样式的文字。
    Text {
        /// 文字内容。
        text: String,
        /// 样式。
        style: InlineStyle,
    },
    /// 可点击链接。
    Link(RichLink),
}

/// 块级片段类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    /// 标题，附带级别（1–6，数字越小字号越大）。
    Heading(u8),
    /// 普通段落。
    Paragraph,
    /// 无序列表项。
    ListItem,
    /// 引用。
    Quote,
}

/// 一段音频/视频/图片引用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichMedia {
    /// 媒体类型。
    pub kind: MediaKind,
    /// 展示用的原始文件名。
    pub label: String,
    /// 附件目录内的文件名，由程序生成。
    pub file_name: String,
}

/// 解析后的一个块。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RichBlock {
    /// 文字块（段落 / 标题 / 列表项 / 引用）。
    Block {
        /// 块类型。
        kind: BlockKind,
        /// 行内片段。
        spans: Vec<RichSpan>,
    },
    /// 独占一行的媒体引用。
    Media(RichMedia),
}

/// 把一段文本解析为块级富文本。
#[must_use]
pub fn parse_document(text: &str) -> Vec<RichBlock> {
    let mut blocks = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            flush_paragraph(&mut blocks, &mut paragraph);
            continue;
        }
        if let Some(media) = parse_media_line(line) {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(RichBlock::Media(media));
            continue;
        }
        if let Some((level, rest)) = heading_text(line) {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(RichBlock::Block {
                kind: BlockKind::Heading(level),
                spans: parse_inline(rest),
            });
            continue;
        }
        if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(RichBlock::Block {
                kind: BlockKind::ListItem,
                spans: parse_inline(rest),
            });
            continue;
        }
        if let Some(rest) = line.strip_prefix("> ") {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(RichBlock::Block {
                kind: BlockKind::Quote,
                spans: parse_inline(rest),
            });
            continue;
        }
        paragraph.push(line.to_string());
    }
    flush_paragraph(&mut blocks, &mut paragraph);
    blocks
}

/// 把一行文本解析为行内片段。
#[must_use]
pub fn parse_inline(text: &str) -> Vec<RichSpan> {
    let mut spans = Vec::new();
    let mut plain = String::new();
    let mut cursor = 0;
    while cursor < text.len() {
        if let Some((span, consumed)) = markup_at(text, cursor) {
            push_plain(&mut spans, &mut plain);
            spans.push(span);
            cursor += consumed;
            continue;
        }
        let character = text[cursor..]
            .chars()
            .next()
            .expect("cursor 始终落在字符边界");
        plain.push(character);
        cursor += character.len_utf8();
    }
    push_plain(&mut spans, &mut plain);
    spans
}

/// 把富文本渲染为可点击链接与文字混排的元素。
///
/// 用于任务内容预览；备注会用带附件目录的 [`render_document`] 让媒体可播放。
pub fn render_rich_text(text: &str, palette: &Palette) -> impl IntoElement {
    render_document(text, None, palette)
}

/// 渲染完整的富文本文档。
///
/// `media` 给出时 `!audio` / `!video` / `!image` 引用会显示播放控制；未给出或
/// 文件缺失时如实标注。
pub fn render_document(text: &str, media: Option<&MediaUi>, palette: &Palette) -> impl IntoElement {
    div().flex().flex_col().gap_2().w_full().children(
        parse_document(text)
            .into_iter()
            .enumerate()
            .map(|(index, block)| render_block(block, index, media, palette)),
    )
}

/// 把本地路径转成 `file://` URI，交给系统默认程序打开。
#[must_use]
pub(crate) fn file_uri(path: &Path) -> String {
    format!("file:///{}", path.display().to_string().replace('\\', "/"))
}

fn render_block(
    block: RichBlock,
    index: usize,
    media: Option<&MediaUi>,
    palette: &Palette,
) -> AnyElement {
    let (kind, spans) = match block {
        RichBlock::Block { kind, spans } => (kind, spans),
        RichBlock::Media(item) => return render_media(item, index, media, palette),
    };
    let mut plain = String::new();
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut links = Vec::new();
    for span in spans {
        match span {
            RichSpan::Text { text, style } => {
                let start = plain.len();
                plain.push_str(&text);
                let range = start..plain.len();
                let highlight = match style {
                    InlineStyle::Plain => None,
                    InlineStyle::Bold => Some(HighlightStyle {
                        font_weight: Some(FontWeight::BOLD),
                        ..HighlightStyle::default()
                    }),
                    InlineStyle::Italic => Some(HighlightStyle {
                        font_style: Some(FontStyle::Italic),
                        ..HighlightStyle::default()
                    }),
                    InlineStyle::Code => Some(HighlightStyle {
                        color: Some(palette.text),
                        background_color: Some(palette.inactive_pill),
                        ..HighlightStyle::default()
                    }),
                };
                if let Some(highlight) = highlight {
                    highlights.push((range, highlight));
                }
            }
            RichSpan::Link(link) => {
                let start = plain.len();
                plain.push_str(&link.label);
                highlights.push((
                    start..plain.len(),
                    HighlightStyle {
                        color: Some(palette.link),
                        ..HighlightStyle::default()
                    },
                ));
                links.push(link);
            }
        }
    }
    let styled = div().child(StyledText::new(plain).with_highlights(highlights));
    let mut container = div()
        .flex()
        .flex_col()
        .gap_1()
        .text_size(TEXT_MD)
        .text_color(palette.text);
    let body = match kind {
        BlockKind::Heading(level) => {
            container = container
                .text_size(heading_size(level))
                .font_weight(FontWeight::BOLD);
            styled
        }
        BlockKind::Paragraph => styled,
        BlockKind::ListItem => div().flex().gap_1().child(div().child("•")).child(styled),
        BlockKind::Quote => {
            container = container
                .border_l_2()
                .border_color(palette.border)
                .pl_2()
                .text_color(palette.text_muted2);
            styled
        }
    };
    let mut container = container.child(body);
    if !links.is_empty() {
        container = container.child(div().flex().flex_col().gap_1().children(
            links.into_iter().enumerate().map(|(link_index, link)| {
                let url = link.url.clone();
                div()
                    .id(format!("rich-link-{index}-{link_index}"))
                    .text_size(TEXT_SM)
                    .text_color(palette.link)
                    .underline()
                    .cursor_pointer()
                    .on_click(move |_ev, _window, cx| {
                        cx.open_url(&url);
                    })
                    .child(link.label)
            }),
        ));
    }
    container.into_any_element()
}

fn render_media(
    media: RichMedia,
    index: usize,
    ui: Option<&MediaUi>,
    palette: &Palette,
) -> AnyElement {
    let path = ui.map(|ui| ui.dir.join(&media.file_name));
    let exists = path.as_ref().is_some_and(|path| path.exists());
    let header = div()
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .child(
            div()
                .flex_shrink_0()
                .text_size(TEXT_SM)
                .px_1()
                .rounded_sm()
                .bg(palette.inactive_pill)
                .text_color(palette.text_muted2)
                .child(media.kind.label()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(TEXT_MD)
                .child(media.label.clone()),
        );
    if !exists {
        return header
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(palette.text_muted2)
                    .child("附件缺失"),
            )
            .into_any_element();
    }
    let path = path.expect("已确认存在");
    // 图片不需要播放器，有没有播放上下文都显示缩略图；
    // 视频给舞台 + 控制条，音频给播放器卡片。
    match media.kind {
        MediaKind::Image => div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .child(header)
            .child(image_thumb(
                format!("rich-image-{index}"),
                &path,
                ui,
                palette,
            ))
            .into_any_element(),
        MediaKind::Video => match ui {
            Some(ui) => div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .child(header)
                .child(media_view::video_card(
                    ui,
                    &path,
                    &media.label,
                    index,
                    palette,
                ))
                .into_any_element(),
            None => header.into_any_element(),
        },
        MediaKind::Audio => match ui {
            Some(ui) => {
                media_view::audio_card(ui, &path, &media.label, index, palette).into_any_element()
            }
            None => header.into_any_element(),
        },
    }
}

/// 图片预览：宽度取「原始宽度」与「内容区宽度」的较小值（高度按比例），双击用系统程序打开原图。
///
/// 给了播放器上下文时会顺手量一次内容区宽度并存回去，下一次渲染就能把大图铺满。
pub(crate) fn image_thumb(
    id: String,
    path: &Path,
    ui: Option<&MediaUi>,
    palette: &Palette,
) -> impl IntoElement {
    let available = ui.and_then(|ui| ui.stage_width).unwrap_or(px(0.));
    let (width, height) = match image_size(path) {
        Some(size) => image_box(size, available),
        None => (THUMB_FALLBACK_WIDTH, THUMB_HEIGHT),
    };
    let open = path.to_path_buf();
    let mut wrapper = div().relative().w_full().flex();
    if let Some(ui) = ui {
        let measure_player = ui.player.clone();
        wrapper = wrapper.child(
            canvas(
                move |layout: Bounds<Pixels>, _window: &mut Window, cx: &mut App| {
                    let measured = layout.size.width;
                    cx.defer(move |cx| {
                        measure_player
                            .update(cx, |player, cx| player.set_stage_width(measured, cx));
                    });
                },
                |_layout, _token, _window: &mut Window, _cx: &mut App| {},
            )
            .absolute()
            .inset_0(),
        );
    }
    wrapper.child(
        div()
            .id(id)
            .w(width)
            .h(height)
            .flex_shrink_0()
            .rounded_md()
            .overflow_hidden()
            .border_1()
            .border_color(palette.border)
            .bg(palette.inactive_pill)
            .cursor_pointer()
            .child(img(path).size_full().object_fit(ObjectFit::Contain))
            .on_click(move |event: &ClickEvent, _window, cx| {
                // 双击才打开：阅读时选中文字经常点到这里，单击就弹外部程序太吵。
                if event.click_count() == 2 {
                    cx.open_url(&file_uri(&open));
                }
            }),
    )
}

/// 播放进度比例（0–1）：时长未知或为零时不填充，超过时长时封顶。
#[must_use]
pub(crate) fn progress_ratio(position: Duration, duration: Option<Duration>) -> f32 {
    duration
        .map(|total| {
            if total.is_zero() {
                0.0
            } else {
                (position.as_secs_f32() / total.as_secs_f32()).clamp(0.0, 1.0)
            }
        })
        .unwrap_or(0.0)
}

/// 一眼识别行内标记，返回片段与实际消费的字节数。
fn markup_at(text: &str, cursor: usize) -> Option<(RichSpan, usize)> {
    let rest = &text[cursor..];
    if rest.starts_with('`')
        && let Some(end) = rest[1..].find('`')
    {
        let body = &rest[1..1 + end];
        if !body.is_empty() && !body.contains('\n') {
            return Some((
                RichSpan::Text {
                    text: body.to_string(),
                    style: InlineStyle::Code,
                },
                end + 2,
            ));
        }
    }
    if rest.starts_with("**")
        && let Some(end) = rest[2..].find("**")
    {
        let body = &rest[2..2 + end];
        if !body.is_empty() && !body.contains('\n') {
            return Some((
                RichSpan::Text {
                    text: body.to_string(),
                    style: InlineStyle::Bold,
                },
                end + 4,
            ));
        }
    }
    if rest.starts_with('*')
        && !rest.starts_with("**")
        && let Some(end) = rest[1..].find('*')
    {
        let body = &rest[1..1 + end];
        if !body.is_empty() && !body.contains('\n') {
            return Some((
                RichSpan::Text {
                    text: body.to_string(),
                    style: InlineStyle::Italic,
                },
                end + 2,
            ));
        }
    }
    if let Some((range, link)) = try_markdown_at(text, cursor) {
        return Some((RichSpan::Link(link), range.len()));
    }
    if rest.starts_with("http://") || rest.starts_with("https://") {
        let end = rest
            .find(|c: char| c.is_whitespace() || c == ')' || c == ']')
            .unwrap_or(rest.len());
        let url = rest[..end].to_string();
        return Some((
            RichSpan::Link(RichLink {
                label: url.clone(),
                url,
            }),
            end,
        ));
    }
    None
}

/// 识别 `#` … `######` 标题行，返回（级别、标题文字）。
fn heading_text(line: &str) -> Option<(u8, &str)> {
    let level = line.bytes().take_while(|byte| *byte == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = line[level..].strip_prefix(' ')?;
    Some((u8::try_from(level).ok()?, rest))
}

/// 生成富文本里的媒体引用：独占一行，渲染时变成可播放卡片。
///
/// 备注与任务内容都靠它把「刚加进来的文件」写进正文，语法与 [`parse_document`]
/// 的 [`parse_media_line`] 一一对应。
#[must_use]
pub(crate) fn media_marker(kind: MediaKind, label: &str, file_name: &str) -> String {
    format!("!{}[{label}]({file_name})", kind.as_str())
}

/// 识别独占一行的媒体引用 `!audio[原名](文件名)`。
fn parse_media_line(line: &str) -> Option<RichMedia> {
    let (kind, rest) = if let Some(rest) = line.strip_prefix("!audio[") {
        (MediaKind::Audio, rest)
    } else if let Some(rest) = line.strip_prefix("!video[") {
        (MediaKind::Video, rest)
    } else {
        (MediaKind::Image, line.strip_prefix("!image[")?)
    };
    let close = rest.find(']')?;
    let label = rest[..close].to_string();
    let rest = rest[close + 1..].strip_prefix('(')?;
    let end = rest.find(')')?;
    let file_name = &rest[..end];
    if !is_plain_file_name(file_name) {
        return None;
    }
    Some(RichMedia {
        kind,
        label,
        file_name: file_name.to_string(),
    })
}

/// 附件文件名必须是单段名字，渲染时不接受路径分隔符。
fn is_plain_file_name(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains('/')
        && !value.contains('\\')
        && !value.contains('\0')
}

fn push_plain(spans: &mut Vec<RichSpan>, plain: &mut String) {
    if !plain.is_empty() {
        spans.push(RichSpan::Text {
            text: std::mem::take(plain),
            style: InlineStyle::Plain,
        });
    }
}

fn flush_paragraph(blocks: &mut Vec<RichBlock>, paragraph: &mut Vec<String>) {
    if paragraph.is_empty() {
        return;
    }
    let text = paragraph.join("\n");
    paragraph.clear();
    blocks.push(RichBlock::Block {
        kind: BlockKind::Paragraph,
        spans: parse_inline(&text),
    });
}

/// 尝试在 `cursor` 处解析一个 markdown 链接 `[label](url)`。
fn try_markdown_at(text: &str, cursor: usize) -> Option<(Range<usize>, RichLink)> {
    let rest = &text[cursor..];
    if !rest.starts_with('[') {
        return None;
    }
    let close = rest.find(']')?;
    let label = rest[1..close].to_string();
    if rest.get(close + 1..close + 2) != Some("(") {
        return None;
    }
    let url_start = close + 2;
    let url_end = rest[url_start..].find(')')? + url_start;
    let url = rest[url_start..url_end].to_string();
    if url.is_empty() {
        return None;
    }
    let end = url_end + 1;
    Some((cursor..cursor + end, RichLink { label, url }))
}

#[cfg(test)]
mod tests;
