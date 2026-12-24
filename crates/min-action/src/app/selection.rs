//! 窗口级文本选择的复制兜底。
//!
//! `SelectableText` 只负责框选与高亮，把内容写进剪贴板的是 `Root` 的 `Copy` 动作。
//! 但复制快捷键会先匹配最深一层键位上下文：焦点停在输入框（备注编辑区、搜索框）时，
//! 输入框自己的复制逻辑会吃掉按键，选中区为空时等于把剪贴板写成空串，用户按 Ctrl+C
//! 就「什么也没复制到」。
//!
//! 这里在动作派发之前拦截复制快捷键：窗口里存在文本选择就复制它并终止派发；没有选择
//! 就放行，编辑器内部的复制、粘贴不受影响。

use gpui_kit::base::TextSelection;
use gpui_kit::{App, ClipboardItem, Keystroke};

/// 安装复制快捷键的拦截器，供应用启动时调用一次。
pub fn install_copy_shortcut(cx: &mut App) {
    cx.intercept_keystrokes(|event, window, cx| {
        if !is_copy_shortcut(&event.keystroke) {
            return;
        }
        let text = TextSelection::selected_text(window, cx).trim().to_string();
        if text.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.stop_propagation();
    })
    .detach();
}

/// 是否「复制选中文本」的快捷键：macOS 是 ⌘C，其他平台是 Ctrl+C。
fn is_copy_shortcut(keystroke: &Keystroke) -> bool {
    let modifiers = keystroke.modifiers;
    let primary = if cfg!(target_os = "macos") {
        modifiers.platform && !modifiers.control
    } else {
        modifiers.control && !modifiers.platform
    };
    keystroke.key == "c" && primary && !modifiers.alt && !modifiers.shift && !modifiers.function
}

#[cfg(test)]
mod tests {
    use super::is_copy_shortcut;
    use gpui_kit::{Keystroke, Modifiers};

    fn press(key: &str, modifiers: Modifiers) -> Keystroke {
        Keystroke {
            key: key.to_owned(),
            key_char: None,
            modifiers,
        }
    }

    /// 平台主修饰键：macOS 是 ⌘，其余是 Ctrl。
    fn primary() -> Modifiers {
        if cfg!(target_os = "macos") {
            Modifiers {
                platform: true,
                ..Modifiers::default()
            }
        } else {
            Modifiers {
                control: true,
                ..Modifiers::default()
            }
        }
    }

    #[test]
    fn platform_copy_keystroke_is_recognized() {
        assert!(
            is_copy_shortcut(&press("c", primary())),
            "平台主修饰键 + C 必须是复制快捷键"
        );
    }

    #[test]
    fn bare_letter_and_other_keys_are_not_the_copy_shortcut() {
        assert!(!is_copy_shortcut(&press("c", Modifiers::default())));
        assert!(
            !is_copy_shortcut(&press("v", primary())),
            "Ctrl+V 是粘贴，不是复制"
        );
    }

    #[test]
    fn extra_modifiers_do_not_count_as_the_plain_copy_shortcut() {
        let with_shift = Modifiers {
            shift: true,
            ..primary()
        };
        assert!(!is_copy_shortcut(&press("c", with_shift)));

        let with_alt = Modifiers {
            alt: true,
            ..primary()
        };
        assert!(!is_copy_shortcut(&press("c", with_alt)));
    }
}
