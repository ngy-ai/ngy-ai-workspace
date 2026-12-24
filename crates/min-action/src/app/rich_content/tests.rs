//! 富文本解析的无头验收（T013 / 备注富文本）。
//!
//! 注意：只显式导入本模块所需的公开项，不能用 `use super::*;`，否则会把父模块
//! 经 `gpui_kit::*` 引入的 gpui `test` 宏一并拉入作用域，遮蔽内置 `#[test]` 导致
//! 宏展开递归。

use super::{
    BlockKind, InlineStyle, RichBlock, RichLink, RichMedia, RichSpan, THUMB_FALLBACK_WIDTH,
    image_box, media_marker, parse_document, parse_inline, progress_ratio,
};
use crate::app::style::heading_size;
use crate::model::MediaKind;
use gpui_kit::{Pixels, px};
use std::time::Duration;

#[test]
fn inline_recognizes_markup_and_keeps_surrounding_text() {
    let spans = parse_inline("前 **粗** 中 *斜* 与 `码` 后");
    assert_eq!(
        spans,
        vec![
            RichSpan::Text {
                text: "前 ".to_string(),
                style: InlineStyle::Plain
            },
            RichSpan::Text {
                text: "粗".to_string(),
                style: InlineStyle::Bold
            },
            RichSpan::Text {
                text: " 中 ".to_string(),
                style: InlineStyle::Plain
            },
            RichSpan::Text {
                text: "斜".to_string(),
                style: InlineStyle::Italic
            },
            RichSpan::Text {
                text: " 与 ".to_string(),
                style: InlineStyle::Plain
            },
            RichSpan::Text {
                text: "码".to_string(),
                style: InlineStyle::Code
            },
            RichSpan::Text {
                text: " 后".to_string(),
                style: InlineStyle::Plain
            },
        ]
    );
}

#[test]
fn inline_finds_markdown_and_bare_links() {
    let spans = parse_inline("见 [官网](https://example.com) 与 http://a.com 结尾");
    let links: Vec<_> = spans
        .into_iter()
        .filter_map(|span| match span {
            RichSpan::Link(link) => Some(link),
            RichSpan::Text { .. } => None,
        })
        .collect();
    assert_eq!(links.len(), 2, "应识别两个链接");
    assert_eq!(links[0].label, "官网");
    assert_eq!(links[0].url, "https://example.com");
    assert_eq!(links[1].label, "http://a.com");
    assert_eq!(links[1].url, "http://a.com");
}

#[test]
fn inline_ignores_unclosed_and_lone_bracket() {
    assert_eq!(
        parse_inline("数组 [1, 2] 不是链接"),
        vec![RichSpan::Text {
            text: "数组 [1, 2] 不是链接".to_string(),
            style: InlineStyle::Plain
        }]
    );
    assert_eq!(
        parse_inline("未闭合 **粗体"),
        vec![RichSpan::Text {
            text: "未闭合 **粗体".to_string(),
            style: InlineStyle::Plain
        }]
    );
}

#[test]
fn document_splits_blocks_and_keeps_paragraph_lines_together() {
    let blocks = parse_document("# 标题\n第一行\n第二行\n\n- 列表项\n> 引用");
    assert_eq!(blocks.len(), 4);
    assert!(matches!(
        blocks[0],
        RichBlock::Block {
            kind: BlockKind::Heading(1),
            ..
        }
    ));
    let RichBlock::Block { kind, spans } = &blocks[1] else {
        panic!("第二块应为段落");
    };
    assert_eq!(*kind, BlockKind::Paragraph);
    assert_eq!(
        spans,
        &vec![RichSpan::Text {
            text: "第一行\n第二行".to_string(),
            style: InlineStyle::Plain
        }]
    );
    assert!(matches!(
        blocks[2],
        RichBlock::Block {
            kind: BlockKind::ListItem,
            ..
        }
    ));
    assert!(matches!(
        blocks[3],
        RichBlock::Block {
            kind: BlockKind::Quote,
            ..
        }
    ));
}

#[test]
fn media_marker_round_trips_through_the_parser() {
    assert_eq!(
        media_marker(MediaKind::Audio, "录音.mp3", "1700000000_0.mp3"),
        "!audio[录音.mp3](1700000000_0.mp3)"
    );
    assert_eq!(
        media_marker(MediaKind::Video, "演示", "1700000001_0.mp4"),
        "!video[演示](1700000001_0.mp4)"
    );
    assert_eq!(
        media_marker(MediaKind::Image, "图", "a.png"),
        "!image[图](a.png)"
    );

    let blocks = parse_document("!image[图](a.png)");
    let RichBlock::Media(media) = &blocks[0] else {
        panic!("生成的引用应被解析为媒体块");
    };
    assert_eq!(media.kind, MediaKind::Image);
    assert_eq!(media.label, "图");
    assert_eq!(media.file_name, "a.png");
}

#[test]
fn progress_ratio_handles_unknown_and_zero_duration() {
    assert_eq!(
        progress_ratio(Duration::from_secs(5), None),
        0.0,
        "时长未知不填充"
    );
    assert_eq!(
        progress_ratio(Duration::from_secs(5), Some(Duration::ZERO)),
        0.0,
        "零时长不填充"
    );
    assert_eq!(
        progress_ratio(Duration::from_secs(5), Some(Duration::from_secs(10))),
        0.5
    );
    assert_eq!(
        progress_ratio(Duration::from_secs(20), Some(Duration::from_secs(10))),
        1.0,
        "超过时长时封顶"
    );
}

#[test]
fn heading_levels_are_parsed_from_one_to_six() {
    let blocks = parse_document("# 一\n## 二\n### 三\n#### 四\n##### 五\n###### 六");
    let levels: Vec<u8> = blocks
        .iter()
        .filter_map(|block| match block {
            RichBlock::Block {
                kind: BlockKind::Heading(level),
                ..
            } => Some(*level),
            _ => None,
        })
        .collect();
    assert_eq!(levels, vec![1, 2, 3, 4, 5, 6], "六个级别都要认出来");
}

#[test]
fn deeper_headings_use_smaller_sizes() {
    let sizes: Vec<Pixels> = (1..=6).map(heading_size).collect();
    assert!(
        sizes.windows(2).all(|pair| pair[0] > pair[1]),
        "标题字号应从一级到六级逐级变小：{sizes:?}"
    );
}

#[test]
fn document_parses_media_lines() {
    let blocks = parse_document(
        "!audio[录音.mp3](1700000000_0.mp3)\n!video[演示](1700000001_0.mp4)\n!image[图](a.png)",
    );
    assert_eq!(
        blocks,
        vec![
            RichBlock::Media(RichMedia {
                kind: MediaKind::Audio,
                label: "录音.mp3".to_string(),
                file_name: "1700000000_0.mp3".to_string(),
            }),
            RichBlock::Media(RichMedia {
                kind: MediaKind::Video,
                label: "演示".to_string(),
                file_name: "1700000001_0.mp4".to_string(),
            }),
            RichBlock::Media(RichMedia {
                kind: MediaKind::Image,
                label: "图".to_string(),
                file_name: "a.png".to_string(),
            }),
        ]
    );
}

#[test]
fn media_line_rejects_paths_and_stays_text() {
    let blocks = parse_document("!audio[x](../escape.mp3)");
    assert!(
        matches!(
            blocks.as_slice(),
            [RichBlock::Block {
                kind: BlockKind::Paragraph,
                ..
            }]
        ),
        "带路径分隔符的文件名必须退化为普通文字，不能去读附件目录外的文件"
    );
}

#[test]
fn links_keep_label_and_url() {
    let spans = parse_inline("[文档](https://doc.example)");
    assert_eq!(
        spans,
        vec![RichSpan::Link(RichLink {
            label: "文档".to_string(),
            url: "https://doc.example".to_string(),
        })]
    );
}

#[test]
fn big_image_is_scaled_down_to_the_available_width() {
    let (width, height) = image_box((2000, 1000), px(600.));
    assert_eq!(width, px(600.), "超大图铺满可用宽度");
    assert_eq!(height, px(300.), "高度按原比例跟着缩");
}

#[test]
fn small_image_is_not_enlarged() {
    let (width, height) = image_box((200, 100), px(600.));
    assert_eq!(width, px(200.), "小图保持原始宽度，不放大");
    assert_eq!(height, px(100.));
}

#[test]
fn unmeasured_width_falls_back_to_a_readable_box() {
    let (width, _) = image_box((2000, 1000), px(0.));
    assert_eq!(width, THUMB_FALLBACK_WIDTH);
}
