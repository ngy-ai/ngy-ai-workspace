//! 校验 `assets/app-icon.ico`：`build.rs` 会把它编进 PE 的 `RT_GROUP_ICON`，
//! 文件一旦被改坏，release 版的 exe 与任务栏就退回系统默认空白图标。
//! 图标由 `scripts/make-icon.ps1` 从 `assets/app-icon.png` 生成。

use std::path::PathBuf;

/// ICO 目录头长度：保留位、类型、帧数各 2 字节。
const HEADER_LEN: usize = 6;
/// 每个目录项固定 16 字节。
const ENTRY_LEN: usize = 16;

fn ico() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/app-icon.ico");
    std::fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "读取 {} 失败：{error}。请运行 pwsh scripts/make-icon.ps1 生成图标",
            path.display()
        )
    })
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// 目录项里记录的边长，0 表示 256（字段只有一个字节）。
fn entry_side(bytes: &[u8], entry: usize) -> usize {
    let raw = bytes[HEADER_LEN + entry * ENTRY_LEN] as usize;
    if raw == 0 { 256 } else { raw }
}

/// 收集目录里各帧的边长，同时顺带断言帧数据没有越界。
fn sides(bytes: &[u8]) -> Vec<usize> {
    let count = u16_at(bytes, 4) as usize;
    assert!(count > 0, "图标里至少要有一帧");
    let mut result = Vec::with_capacity(count);
    for entry in 0..count {
        let base = HEADER_LEN + entry * ENTRY_LEN;
        let length = u32_at(bytes, base + 8) as usize;
        let offset = u32_at(bytes, base + 12) as usize;
        assert!(length > 0, "第 {entry} 帧没有数据");
        assert!(
            offset + length <= bytes.len(),
            "第 {entry} 帧数据越界：offset={offset} length={length} 文件={}",
            bytes.len()
        );
        result.push(entry_side(bytes, entry));
    }
    result
}

#[test]
fn ico_has_valid_directory_header() {
    let bytes = ico();
    assert!(bytes.len() > HEADER_LEN, "文件太短，不是合法的 ICO");
    assert_eq!(u16_at(&bytes, 0), 0, "保留位必须为 0");
    assert_eq!(u16_at(&bytes, 2), 1, "类型必须为 1（图标），2 是光标");
}

#[test]
fn ico_covers_shell_used_sizes() {
    let bytes = ico();
    let sides = sides(&bytes);
    // 16/32 用于列表与小图标，48 用于中图标，256 用于大图标视图。
    for expected in [16, 32, 48, 256] {
        assert!(
            sides.contains(&expected),
            "缺少 {expected}x{expected} 档位，当前只有 {sides:?}"
        );
    }
}

#[test]
fn ico_frames_are_32bit_argb() {
    let bytes = ico();
    let count = u16_at(&bytes, 4) as usize;
    for entry in 0..count {
        let base = HEADER_LEN + entry * ENTRY_LEN;
        assert_eq!(
            u16_at(&bytes, base + 4),
            1,
            "第 {entry} 帧的 planes 必须为 1"
        );
        assert_eq!(
            u16_at(&bytes, base + 6),
            32,
            "第 {entry} 帧必须是 32 位带 alpha 的颜色，否则小尺寸会出黑边"
        );
    }
}
