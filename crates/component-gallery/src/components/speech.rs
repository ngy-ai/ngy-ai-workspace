//! Speech 示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/speech/
//! 要点：`SpeechState` 管理听写会话，`SpeechButton` 切换开始/停止，
//! `SpeechWaveform` 展示音量波形。真正采集需要为 gpui-kit 启用 `speech` feature。
//! 顶部配置项切换不支持时的按钮显示与波形展示。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::speech::{SpeechButton, SpeechState, SpeechWaveform};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("speech-show-unsupported", "show_when_unsupported", true),
    ("speech-waveform", "waveform", true),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let show_unsupported = example.options.flag("speech-show-unsupported", true);
    let waveform = example.options.flag("speech-waveform", true);
    let speech = cx.new(SpeechState::new);
    let capturing = speech.read(cx).status().is_capturing();
    let status = if capturing {
        "正在采集音频…"
    } else {
        "当前空闲"
    };

    let mut controls = h_flex().gap_3().items_center().child(
        SpeechButton::new(&speech)
            .small()
            .show_when_unsupported(show_unsupported),
    );
    if waveform {
        controls = controls.child(SpeechWaveform::new(&speech).w(px(96.)).small());
    }
    controls = controls.child(div().text_sm().child(status));

    let content = v_flex()
        .gap_4()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("点击麦克风按钮开始或停止听写；识别出的文字会填入下方输入框。"),
        )
        .child(controls)
        .child(Input::new(&example.input));
    let tip = "未启用 `speech` feature 或平台无可用识别器时，按钮只作示意；可通过 `SpeechState::recognizer(...)` 接入自定义服务。";
    let options = example.options_panel(cx, FLAGS, CHOICES);

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Speech 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("语音输入把麦克风采集与语音识别封装为可替换的会话，识别结果交给调用方处理。"),
                ),
        )
        .child(options)
        .child(
            div()
                .w_full()
                .p_6()
                .rounded_xl()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(content),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(tip),
        )
}

crate::component_test!("speech");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "speech",
            &[("speech-show-unsupported", true), ("speech-waveform", true)],
            &[],
            cx,
        )
        .await;
    }
}
