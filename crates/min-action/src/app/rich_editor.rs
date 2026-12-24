//! 共用的 Markdown 富文本编辑器（备注面板与任务内容对话框都用它）。
//!
//! 编辑区按 Obsidian 的实时预览工作：打字时标记符号（`**`、`#`、`-`、`> `、
//! `[...](...)`）淡化，被标记的文字立刻带上加粗、斜体、代码底色或链接色，不必等
//! 保存（样式计算见 [`markdown`]）。
//!
//! 工具栏与编辑区分开摆：备注面板要把图片/音频/视频按钮编进同一行（附件目录各归各的），
//! 对话框里只要格式按钮。阅读态由使用方自己渲染 `render_document`，这里只管编辑。

use std::rc::Rc;

use gpui::{App, Context, Entity, Render, Window};
use gpui_kit::component::input::{
    Editor, EditorState, InputEvent, TextDecoration, TextDecorationCollection,
};
use gpui_kit::component::theme::Theme;
use gpui_kit::*;

use crate::palette::Palette;

use super::style::{SurfaceExt, TEXT_MD};

pub(crate) mod markdown;

/// 空内容时的占位提示：备注与任务内容是同一类文本。
pub(crate) const PLACEHOLDER: &str = "用 Markdown 写点什么…";

/// 带实时 Markdown 样式的编辑器。
///
/// 只负责「源码 + 样式」；高度与摆放由使用方决定（见 [`editor_box`]）。
pub(crate) struct RichEditor {
    state: Entity<EditorState>,
    /// 编辑区里 Markdown 的实时样式集合，源码一变就整体替换。
    decorations: TextDecorationCollection,
}

impl RichEditor {
    /// 用初始文本构造编辑器；内容变化时自动重算样式。
    pub(crate) fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        initial: &str,
        placeholder: &'static str,
    ) -> Self {
        // 写的是散文而不是代码：不要行号与折叠，长行自动换行，也不自动补括号。
        let state = cx.new(|c| {
            EditorState::new(window, c)
                .line_number(false)
                .folding(false)
                .auto_close(false)
                .smart_indent(false)
                .soft_wrap(true)
                .placeholder(placeholder)
                .default_value(initial)
        });
        let decorations = {
            let palette = Palette::from_cx(cx);
            let decorations = decorations_for(initial, &palette);
            state.update(cx, |state, cx| {
                state.create_decorations_collection(decorations, cx)
            })
        };
        // 源码一变就重算样式，编辑区始终按最新 Markdown 渲染。
        cx.subscribe(&state, |this, _state, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.refresh_decorations(cx);
            }
        })
        .detach();
        Self { state, decorations }
    }

    /// 编辑器状态句柄：工具栏按钮与使用方插入文本时用。
    pub(crate) fn state(&self) -> Entity<EditorState> {
        self.state.clone()
    }

    /// 当前源码。
    pub(crate) fn value(&self, cx: &App) -> String {
        self.state.read(cx).value().to_string()
    }

    /// 按当前源码重算编辑区的 Markdown 样式。
    fn refresh_decorations(&mut self, cx: &mut Context<Self>) {
        let palette = Palette::from_cx(cx);
        let source = self.state.read(cx).value().to_string();
        self.decorations.set(decorations_for(&source, &palette), cx);
    }
}

impl Render for RichEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let font_family = Theme::global(cx).font_family.clone();
        // 用 `flex_1` 而不是百分比高度：编辑区必须按父容器分到的空间定尺寸，
        // 否则它会按正文行数撑开，把撑满剩余高度的布局顶出容器。
        Editor::new(&self.state)
            .flex_1()
            .min_h(px(0.))
            .min_w(px(0.))
            .font_family(font_family)
            .text_size(TEXT_MD)
    }
}

/// 格式工具栏：加粗、斜体、代码、标题、列表、链接。
///
/// `extras` 放使用方自己的按钮（备注面板的图片/音频/视频），排在格式按钮之后。
pub(crate) fn toolbar(
    palette: &Palette,
    state: &Entity<EditorState>,
    extras: Vec<AnyElement>,
) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap_1()
        .child(wrap_button(
            "fmt-bold",
            "加粗",
            "**",
            state.clone(),
            palette,
        ))
        .child(wrap_button(
            "fmt-italic",
            "斜体",
            "*",
            state.clone(),
            palette,
        ))
        .child(wrap_button("fmt-code", "代码", "`", state.clone(), palette))
        .child(insert_button(
            "fmt-heading",
            "标题",
            "# ",
            state.clone(),
            palette,
        ))
        .child(insert_button(
            "fmt-list",
            "列表",
            "- ",
            state.clone(),
            palette,
        ))
        .child(insert_button(
            "fmt-link",
            "链接",
            "[文字](https://)",
            state.clone(),
            palette,
        ))
        .children(extras)
}

/// 工具栏 + 编辑区，供页面里直接嵌一块富文本编辑框。
///
/// `height` 给固定高度（弹窗里的小编辑框）；传 `None` 时编辑区吃满父容器的剩余高度，
/// 父容器随窗口缩放、最大化 / 还原重算，编辑区跟着自动调整。
pub(crate) fn editor_box(
    palette: &Palette,
    state: &Entity<EditorState>,
    editor: Entity<RichEditor>,
    height: Option<Pixels>,
    extras: Vec<AnyElement>,
) -> Div {
    let frame = div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .child(toolbar(palette, state, extras));
    // 编辑区始终是纵向 flex 里能压缩的一项：父容器给多少高度就用多少。
    let area = div()
        .flex()
        .flex_col()
        .w_full()
        .min_h(px(0.))
        .min_w(px(0.))
        .child(editor);
    match height {
        Some(height) => frame.child(area.h(height)),
        None => frame.flex_1().min_h(px(0.)).child(area.flex_1()),
    }
}

/// 「编辑 / 阅读」切换；回调收到的是「是否切到阅读」。
pub(crate) fn view_switch(
    palette: &Palette,
    reading: bool,
    on_select: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Div {
    let on_select = Rc::new(on_select);
    // 切换按钮不参与收缩：窄窗口下要压的是两边之间的空白，不是按钮本身。
    let mut row = div().flex().flex_shrink_0().gap_1();
    for (target, label, id) in [
        (false, "编辑", "rich-view-editing"),
        (true, "阅读", "rich-view-reading"),
    ] {
        let on_select = on_select.clone();
        row = row.child(
            div()
                .id(id)
                .soft_button(palette, reading == target)
                .child(label)
                .on_click(move |_ev, window, cx| on_select(target, window, cx)),
        );
    }
    row
}

/// 选中文本则用标记包裹，否则插入一对标记。
fn wrap_button(
    id: &'static str,
    label: &'static str,
    marker: &'static str,
    state: Entity<EditorState>,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .id(id)
        .soft_button(palette, false)
        .child(label)
        .on_click(move |_ev, window, cx| {
            state.update(cx, |state, cx| {
                let selected = state.selected_text().to_string();
                if selected.is_empty() {
                    state.insert(format!("{marker}{marker}"), window, cx);
                } else {
                    state.replace(format!("{marker}{selected}{marker}"), window, cx);
                }
            });
        })
}

/// 在光标处插入一段固定文本（标题、列表、链接模板）。
fn insert_button(
    id: &'static str,
    label: &'static str,
    text: &'static str,
    state: Entity<EditorState>,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .id(id)
        .soft_button(palette, false)
        .child(label)
        .on_click(move |_ev, window, cx| {
            state.update(cx, |state, cx| state.insert(text, window, cx));
        })
}

/// 把 Markdown 源码算成编辑器能用的文本装饰。
fn decorations_for(source: &str, palette: &Palette) -> Vec<TextDecoration> {
    markdown::decorations(source, palette)
        .into_iter()
        .map(|(range, style)| TextDecoration::new(range, style))
        .collect()
}
