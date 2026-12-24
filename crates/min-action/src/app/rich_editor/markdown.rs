//! 富文本编辑区的 Markdown 实时样式（Obsidian 式实时预览）。
//!
//! 把源码里的「哪几个字节区间用什么样式」算出来，交给编辑器做文本装饰；
//! 标记符号（`**`、`#`、`-`、`>`、`[...](...)`）淡化，被标记的文字按语义渲染，
//! 于是边打字边看到接近成品的排版。备注与任务内容共用这份实现。
//! 纯函数，不依赖 GPU，便于单元测试。
//!
//! 语法与 [`super::super::rich_content`] 保持一致：`**加粗**`、`*斜体*`、
//! `` `代码` ``、`[文字](地址)`、裸 `http(s)://` 地址、`# 标题`、`- 列表`、
//! `> 引用`，以及独占一行的 `!audio[...]` / `!video[...]` / `!image[...]` 引用。

use std::ops::Range;

use gpui_kit::{FontStyle, FontWeight, HighlightStyle};

use crate::palette::Palette;

/// 算出整篇 Markdown 的文本装饰，区间是源码里的字节偏移。
#[must_use]
pub(crate) fn decorations(source: &str, palette: &Palette) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut decorations = Vec::new();
    let mut offset = 0;
    for raw in source.split('\n') {
        // 行尾的 `\r` 不参与样式，但仍占字节，偏移要按原始长度推进。
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let start = offset;
        offset += raw.len() + 1;
        if line.trim().is_empty() {
            continue;
        }
        style_line(line, start, palette, &mut decorations);
    }
    decorations
}

/// 标记符号的样式：淡到几乎看不见，只在不打搅阅读的前提下提示语法。
fn marker_style(palette: &Palette) -> HighlightStyle {
    HighlightStyle {
        color: Some(palette.text_muted),
        fade_out: Some(0.5),
        ..HighlightStyle::default()
    }
}

fn bold_style() -> HighlightStyle {
    HighlightStyle {
        font_weight: Some(FontWeight::BOLD),
        ..HighlightStyle::default()
    }
}

fn italic_style() -> HighlightStyle {
    HighlightStyle {
        font_style: Some(FontStyle::Italic),
        ..HighlightStyle::default()
    }
}

fn code_style(palette: &Palette) -> HighlightStyle {
    HighlightStyle {
        background_color: Some(palette.inactive_pill),
        ..HighlightStyle::default()
    }
}

fn link_style(palette: &Palette) -> HighlightStyle {
    HighlightStyle {
        color: Some(palette.link),
        ..HighlightStyle::default()
    }
}

fn push(
    decorations: &mut Vec<(Range<usize>, HighlightStyle)>,
    range: Range<usize>,
    style: HighlightStyle,
) {
    if range.start < range.end {
        decorations.push((range, style));
    }
}

/// 一行一块：媒体引用整行成块，标题 / 引用 / 列表先处理前缀，再处理行内标记。
fn style_line(
    line: &str,
    start: usize,
    palette: &Palette,
    decorations: &mut Vec<(Range<usize>, HighlightStyle)>,
) {
    let end = start + line.len();
    if is_media_line(line) {
        push(
            decorations,
            start..end,
            HighlightStyle {
                background_color: Some(palette.inactive_pill),
                color: Some(palette.text_muted2),
                ..HighlightStyle::default()
            },
        );
        return;
    }
    if let Some(prefix) = heading_prefix_len(line) {
        push(decorations, start..start + prefix, marker_style(palette));
        push(
            decorations,
            start + prefix..end,
            HighlightStyle {
                color: Some(palette.text),
                ..bold_style()
            },
        );
        inline_styles(&line[prefix..], start + prefix, palette, decorations);
        return;
    }
    if let Some(prefix) = quote_prefix_len(line) {
        push(decorations, start..start + prefix, marker_style(palette));
        push(
            decorations,
            start + prefix..end,
            HighlightStyle {
                color: Some(palette.text_muted2),
                ..italic_style()
            },
        );
        inline_styles(&line[prefix..], start + prefix, palette, decorations);
        return;
    }
    if let Some(prefix) = list_prefix_len(line) {
        push(decorations, start..start + prefix, marker_style(palette));
        inline_styles(&line[prefix..], start + prefix, palette, decorations);
        return;
    }
    inline_styles(line, start, palette, decorations);
}

/// 行内标记：加粗、斜体、行内代码、Markdown 链接与裸地址。
fn inline_styles(
    text: &str,
    base: usize,
    palette: &Palette,
    decorations: &mut Vec<(Range<usize>, HighlightStyle)>,
) {
    let mut cursor = 0;
    while cursor < text.len() {
        let rest = &text[cursor..];
        let at = base + cursor;
        if let Some(body) = wrapped(rest, at, "**") {
            push(decorations, at..at + 2, marker_style(palette));
            push(decorations, body.clone(), bold_style());
            push(decorations, body.end..body.end + 2, marker_style(palette));
            inline_styles(
                &text[body.start - base..body.end - base],
                body.start,
                palette,
                decorations,
            );
            cursor = body.end - base + 2;
            continue;
        }
        if let Some(body) = wrapped(rest, at, "*") {
            push(decorations, at..at + 1, marker_style(palette));
            push(decorations, body.clone(), italic_style());
            push(decorations, body.end..body.end + 1, marker_style(palette));
            inline_styles(
                &text[body.start - base..body.end - base],
                body.start,
                palette,
                decorations,
            );
            cursor = body.end - base + 1;
            continue;
        }
        if let Some(body) = wrapped(rest, at, "`") {
            push(decorations, at..at + 1, marker_style(palette));
            push(decorations, body.clone(), code_style(palette));
            push(decorations, body.end..body.end + 1, marker_style(palette));
            cursor = body.end - base + 1;
            continue;
        }
        if let Some(consumed) = link_styles(rest, at, palette, decorations) {
            cursor += consumed;
            continue;
        }
        if rest.starts_with("http://") || rest.starts_with("https://") {
            let len = rest
                .find(|c: char| c.is_whitespace() || c == ')' || c == ']')
                .unwrap_or(rest.len());
            push(
                decorations,
                base + cursor..base + cursor + len,
                link_style(palette),
            );
            cursor += len;
            continue;
        }
        let step = rest.chars().next().map_or(1, char::len_utf8);
        cursor += step;
    }
}

/// 在 `rest`（源码里 `at` 处的文本）开头匹配一对 `marker`，返回正文的绝对区间。
fn wrapped(rest: &str, at: usize, marker: &str) -> Option<Range<usize>> {
    let inner = rest.strip_prefix(marker)?;
    // 单个 `*` 不能把 `**` 的开头吃掉：斜体要求后面紧跟正文。
    if marker == "*" && inner.starts_with('*') {
        return None;
    }
    let body_len = inner.find(marker)?;
    if body_len == 0 || inner[..body_len].contains('\n') {
        return None;
    }
    Some(at + marker.len()..at + marker.len() + body_len)
}

/// 在 `text` 开头匹配 `[文字](地址)`，返回消费的字节数。
fn link_styles(
    text: &str,
    base: usize,
    palette: &Palette,
    decorations: &mut Vec<(Range<usize>, HighlightStyle)>,
) -> Option<usize> {
    let rest = text.strip_prefix('[')?;
    let close = rest.find(']')?;
    let after = rest[close + 1..].strip_prefix('(')?;
    let url_end = after.find(')')?;
    if url_end == 0 {
        return None;
    }
    let label_len = close;
    if label_len == 0 {
        return None;
    }
    push(decorations, base..base + 1, marker_style(palette));
    push(
        decorations,
        base + 1..base + 1 + label_len,
        link_style(palette),
    );
    let consumed = 1 + close + 1 + 1 + url_end + 1;
    push(
        decorations,
        base + 1 + label_len..base + consumed,
        marker_style(palette),
    );
    Some(consumed)
}

fn is_media_line(line: &str) -> bool {
    line.starts_with("!audio[") || line.starts_with("!video[") || line.starts_with("!image[")
}

/// 标题前缀 `# ` … `###### ` 的长度（`#` 的个数加空格）。
fn heading_prefix_len(line: &str) -> Option<usize> {
    let level = line.bytes().take_while(|byte| *byte == b'#').count();
    if (1..=6).contains(&level) && line[level..].starts_with(' ') {
        Some(level + 1)
    } else {
        None
    }
}

fn quote_prefix_len(line: &str) -> Option<usize> {
    let rest = line.strip_prefix('>')?;
    if rest.starts_with(' ') {
        Some(line.len() - rest.len() + 1)
    } else {
        None
    }
}

fn list_prefix_len(line: &str) -> Option<usize> {
    if line.starts_with("- ") || line.starts_with("* ") {
        Some(2)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::decorations;
    use crate::palette::Palette;
    use gpui_kit::{FontStyle, FontWeight, HighlightStyle, Hsla};

    /// 取覆盖 `at` 的第一个装饰样式。
    fn style_at(
        decorations: &[(std::ops::Range<usize>, HighlightStyle)],
        at: usize,
    ) -> Option<HighlightStyle> {
        decorations
            .iter()
            .find(|(range, _)| range.contains(&at))
            .map(|(_, style)| *style)
    }

    fn color_at(
        decorations: &[(std::ops::Range<usize>, HighlightStyle)],
        at: usize,
    ) -> Option<Hsla> {
        style_at(decorations, at).and_then(|style| style.color)
    }

    fn weight_at(
        decorations: &[(std::ops::Range<usize>, HighlightStyle)],
        at: usize,
    ) -> Option<FontWeight> {
        style_at(decorations, at).and_then(|style| style.font_weight)
    }

    fn slant_at(
        decorations: &[(std::ops::Range<usize>, HighlightStyle)],
        at: usize,
    ) -> Option<FontStyle> {
        style_at(decorations, at).and_then(|style| style.font_style)
    }

    fn background_at(
        decorations: &[(std::ops::Range<usize>, HighlightStyle)],
        at: usize,
    ) -> Option<Hsla> {
        style_at(decorations, at).and_then(|style| style.background_color)
    }

    fn faded_at(decorations: &[(std::ops::Range<usize>, HighlightStyle)], at: usize) -> bool {
        style_at(decorations, at).is_some_and(|style| style.fade_out.is_some())
    }

    #[test]
    fn empty_source_has_no_decorations() {
        assert!(decorations("", &Palette::default()).is_empty());
    }

    #[test]
    fn bold_markers_are_faded_and_body_is_bold() {
        let palette = Palette::default();
        let decorations = decorations("**bold**", &palette);

        assert_eq!(
            color_at(&decorations, 0),
            Some(palette.text_muted),
            "标记应淡化"
        );
        assert!(faded_at(&decorations, 0), "标记应半透明");
        assert_eq!(weight_at(&decorations, 0), None, "标记本身不加粗");

        assert_eq!(weight_at(&decorations, 2), Some(FontWeight::BOLD));
        assert_eq!(weight_at(&decorations, 5), Some(FontWeight::BOLD));
        assert_eq!(color_at(&decorations, 7), Some(palette.text_muted));
    }

    #[test]
    fn italic_body_is_italic_and_code_gets_a_background() {
        let palette = Palette::default();
        let decorations = decorations("*slanted* `code`", &palette);

        assert_eq!(slant_at(&decorations, 1), Some(FontStyle::Italic));
        assert_eq!(background_at(&decorations, 11), Some(palette.inactive_pill));
    }

    #[test]
    fn heading_markers_are_recognized_up_to_six_levels() {
        let palette = Palette::default();
        let decorations = decorations("##### 五级", &palette);

        assert_eq!(color_at(&decorations, 0), Some(palette.text_muted));
        assert_eq!(weight_at(&decorations, 6), Some(FontWeight::BOLD));
    }

    #[test]
    fn heading_prefix_is_faded_and_text_is_bold() {
        let palette = Palette::default();
        let decorations = decorations("## 标题", &palette);

        assert_eq!(color_at(&decorations, 0), Some(palette.text_muted));
        assert_eq!(weight_at(&decorations, 3), Some(FontWeight::BOLD));
    }

    #[test]
    fn list_and_quote_lines_mark_their_prefixes() {
        let palette = Palette::default();
        // 「- 列表」8 字节 + 换行，引用行从第 9 字节开始，`> ` 之后是正文。
        let decorations = decorations("- 列表\n> 引用", &palette);

        assert_eq!(color_at(&decorations, 0), Some(palette.text_muted));
        assert_eq!(color_at(&decorations, 11), Some(palette.text_muted2));
        assert_eq!(slant_at(&decorations, 11), Some(FontStyle::Italic));
    }

    #[test]
    fn media_line_is_one_block() {
        let palette = Palette::default();
        let source = "!audio[录音](1.mp3)";
        let decorations = decorations(source, &palette);

        assert_eq!(background_at(&decorations, 0), Some(palette.inactive_pill));
        assert_eq!(
            background_at(&decorations, source.len() - 1),
            Some(palette.inactive_pill),
            "整行都应带块底色"
        );
    }

    #[test]
    fn link_label_is_link_colored() {
        let palette = Palette::default();
        let decorations = decorations("[例子](https://a.b)", &palette);

        assert_eq!(color_at(&decorations, 1), Some(palette.link));
        assert_eq!(color_at(&decorations, 0), Some(palette.text_muted));
    }

    #[test]
    fn offsets_follow_previous_lines() {
        let palette = Palette::default();
        // 「第一行」9 字节 + 换行 1 字节，第二行从 10 开始。
        let decorations = decorations("第一行\n**粗**", &palette);

        assert_eq!(color_at(&decorations, 10), Some(palette.text_muted));
        assert_eq!(weight_at(&decorations, 12), Some(FontWeight::BOLD));
    }

    #[test]
    fn carriage_returns_are_skipped_without_shifting_offsets() {
        let palette = Palette::default();
        let decorations = decorations("甲\r\n*乙*", &palette);

        assert_eq!(slant_at(&decorations, 6), Some(FontStyle::Italic));
    }
}
