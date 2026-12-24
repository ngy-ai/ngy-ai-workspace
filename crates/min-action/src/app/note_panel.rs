//! 行动备注面板（T012 / 018）：待办页右侧的内嵌编辑区。
//!
//! 备注写成 Markdown，编辑区用与任务内容对话框同一个富文本编辑器
//! （[`rich_editor`]）：打字时标记符号淡化，被标记的文字立刻带上加粗、斜体、
//! 代码底色或链接色，不必等保存。工具栏负责插入语法与图片/音频/视频（可从本地
//! 文件或 S3 存储中选择，复制进附件目录、写库，并在正文插入 `!audio[...]` 之类的引用）。
//!
//! 视图像 Obsidian 一样分两种：「编辑」用编辑器改源码，「阅读」只显示渲染结果，
//! 媒体卡片可直接播放。保存经 `Store::set_action_note` 写库（空白被规范为清除），
//! 取消时删掉本次插入的媒体。

use std::path::Path;
use std::sync::Arc;

use crate::palette::Palette;
use gpui::{Context, Entity, FontWeight, PathPromptOptions, Render, Window};
use gpui_kit::base::SelectableText;
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{
    Sizable as _,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::app::MinActionApp;
use crate::app::media_player::MediaPlayer;
use crate::app::rich_content::{MediaUi, render_document, render_rich_text};
use crate::app::rich_editor::{self, RichEditor};
use crate::attachment::AttachmentStore;
use crate::model::{ActionId, DomainError, MediaKind};
use crate::store::Store;

use super::style::{SurfaceExt, TEXT_SM, TEXT_XL, Tone};

pub(crate) mod media;

/// 备注面板的来源任务上下文：标题、富内容描述与既有备注。
pub(crate) struct NoteContext {
    pub task_name: String,
    pub task_description: Option<String>,
    pub current_note: Option<String>,
}

/// 面板的两个分区：「任务内容」只读，「备注」可编辑。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum NoteTab {
    /// 来源任务的富内容描述，只用于对照查看。
    Content,
    /// 本条行动的备注，可编辑、可插媒体。
    #[default]
    Note,
}

impl NoteTab {
    /// 切换按钮的文案与元素 id，数组顺序即展示顺序。
    const ALL: [(Self, &'static str, &'static str); 2] = [
        (Self::Content, "任务内容", "note-tab-content"),
        (Self::Note, "备注", "note-tab-note"),
    ];
}

/// 备注区的两种视图：Obsidian 式的「编辑」与「阅读」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoteView {
    /// 编辑 Markdown 源码，实时显示样式。
    Edit,
    /// 只读渲染结果，媒体卡片可播放。
    Reading,
}

/// 待办页右侧的行动备注面板。
pub(crate) struct NotePanel {
    action_id: ActionId,
    task_name: String,
    task_description: Option<String>,
    /// 带实时 Markdown 样式的备注编辑区。
    editor: Entity<RichEditor>,
    /// 当前分区：默认「备注」。
    tab: NoteTab,
    /// 当前视图。
    view: NoteView,
    /// 备注里媒体的应用内播放器。
    player: Entity<MediaPlayer>,
    store: Arc<Store>,
    attachments: AttachmentStore,
    root: Entity<MinActionApp>,
    inserted: Vec<media::InsertedMedia>,
    error: Option<String>,
    /// 最近一次保存成功的提示；再次编辑内容时收起。
    status: Option<String>,
}

impl NotePanel {
    /// 用来源任务上下文与既有备注构造面板。
    pub(crate) fn new(
        context: NoteContext,
        action_id: ActionId,
        store: Arc<Store>,
        root: Entity<MinActionApp>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial = context.current_note.unwrap_or_default();
        let editor = cx.new(|c| RichEditor::new(window, c, &initial, rich_editor::PLACEHOLDER));
        let note_state = editor.read(cx).state();
        // 内容一改就和库里存的不一样了，「已保存」不再成立。
        cx.subscribe(&note_state, |this, _state, event, cx| {
            if matches!(event, InputEvent::Change) && this.status.take().is_some() {
                cx.notify();
            }
        })
        .detach();
        let attachments = store.attachment_store();
        let player = cx.new(|_| MediaPlayer::new());
        // 播放器状态变化（进度、暂停、停止、错误）要带动面板重绘。
        cx.observe(&player, |_, _, cx| cx.notify()).detach();
        Self {
            action_id,
            task_name: context.task_name,
            task_description: context.task_description,
            editor,
            tab: NoteTab::default(),
            view: NoteView::Edit,
            player,
            store,
            attachments,
            root,
            inserted: Vec::new(),
            error: None,
            status: None,
        }
    }

    /// 选择文件后插入媒体：复制、写库，再把引用插到光标处（保证独占一行）。
    fn insert_media(&mut self, source: &Path, window: &mut Window, cx: &mut Context<Self>) {
        match media::insert_media(&self.store, &self.attachments, self.action_id, source) {
            Ok(inserted) => self.apply_inserted_media(inserted, window, cx),
            Err(error) => {
                self.error = Some(format!("插入媒体失败：{error}"));
                cx.notify();
            }
        }
    }

    /// 把已插入的媒体引用写到光标处，并记入本次未保存列表。
    ///
    /// 本地插入与 S3 选择对话框都走这里；取消或保存时据此清理未引用附件。
    pub(crate) fn apply_inserted_media(
        &mut self,
        inserted: media::InsertedMedia,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let marker = inserted.marker.clone();
        let note_state = self.editor.read(cx).state();
        note_state.update(cx, |state, cx| {
            let prefix = if state.value().ends_with('\n') || state.value().is_empty() {
                ""
            } else {
                "\n"
            };
            state.insert(format!("{prefix}{marker}\n"), window, cx);
        });
        self.inserted.push(inserted);
        self.error = None;
        cx.notify();
    }

    /// 打开 S3 媒体选择对话框，选中后回写到本备注面板。
    fn open_s3_picker(&mut self, kind: MediaKind, window: &mut Window, cx: &mut Context<Self>) {
        let panel = cx.entity().downgrade();
        let action_id = self.action_id;
        let root = self.root.clone();
        root.update(cx, |root, cx| {
            root.open_s3_media_dialog(panel, action_id, kind, window, cx);
            cx.notify();
        });
    }

    /// 取消编辑：清掉本次插入的媒体，避免留下没有引用的附件。
    pub(crate) fn discard_inserted(&mut self) {
        media::discard_media(
            &self.store,
            &self.attachments,
            self.action_id,
            &self.inserted,
        );
        self.inserted.clear();
    }

    /// 保存成功后的清理：正文里已被删掉的媒体引用不再保留记录与文件。
    fn prune_inserted(&mut self, note: &str) {
        let removed = media::prune_unreferenced(
            &self.store,
            &self.attachments,
            self.action_id,
            &self.inserted,
            note,
        );
        if removed > 0 {
            tracing::info!("保存备注时清理未引用的媒体 {removed} 条");
        }
        self.inserted.clear();
    }

    /// 本条行动的附件目录，用于渲染媒体引用。
    fn media_dir(&self) -> std::path::PathBuf {
        self.attachments.action_dir(self.action_id)
    }
}

impl Render for NotePanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let task_name = self.task_name.clone();
        let task_description = self.task_description.clone();
        let editor = self.editor.clone();
        let note_state = self.editor.read(cx).state();
        let root = self.root.clone();
        let store = self.store.clone();
        let action_id = self.action_id;
        let panel = cx.entity().clone();
        let error = self.error.clone();
        let status = self.status.clone();
        let p = Palette::from_cx(cx);
        let preview = self.editor.read(cx).value(cx);
        let media_dir = self.media_dir();
        let media_ui = MediaUi {
            dir: media_dir.clone(),
            player: self.player.clone(),
            state: self.player.read(cx).snapshot(),
            frame: self.player.read(cx).frame(),
            preview: self.player.read(cx).preview_frame(),
            stage_width: self.player.read(cx).stage_width(),
        };
        let error = error.or_else(|| {
            self.player
                .read(cx)
                .error()
                .map(std::string::ToString::to_string)
        });
        let view = self.view;
        let tab = self.tab;
        // 「编辑」是带 Markdown 样式的源码，「阅读」是渲染结果。
        let body = match view {
            NoteView::Edit => self.editor.clone().into_any_element(),
            NoteView::Reading => div()
                .id("note-reading")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .when(preview.trim().is_empty(), |this| {
                    this.child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(p.text_muted2)
                            .child("还没有内容，切回「编辑」写点什么。"),
                    )
                })
                .child(render_document(&preview, Some(&media_ui), &p))
                .into_any_element(),
        };

        // 标题只写任务名：现在是「任务内容 / 备注」两个分区，前缀「备注」会误导。
        let card = div()
            .id("note-panel")
            .flex()
            .flex_col()
            .gap_2()
            .h_full()
            .min_h(px(0.))
            .min_w(px(0.))
            .p_3()
            .surface_card(&p)
            .child(
                div()
                    .text_size(TEXT_XL)
                    .font_weight(FontWeight::BOLD)
                    // 标题可框选；Ctrl+C 由 `app::selection` 在窗口级兜底，
                    // 焦点停在备注编辑区时也能复制。
                    .child(SelectableText::new("note-title", task_name)),
            )
            .child(note_tabs(&p, &panel, tab));

        match tab {
            // 备注可编辑：工具栏、编辑/阅读切换与正文。
            NoteTab::Note => card
                .child(rich_editor::toolbar(
                    &p,
                    &note_state,
                    media_buttons(&panel, &p),
                ))
                .child(
                    div()
                        .id("note-editor")
                        .flex()
                        .flex_col()
                        .gap_1()
                        .flex_1()
                        .min_w(px(0.))
                        .min_h(px(0.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(div().section_title(&p).child("备注（Markdown）"))
                                .child(view_switch(&p, &panel, view)),
                        )
                        .child(body),
                )
                // 提示与操作按钮同一行：左侧是保存结果，右侧是「取消 / 保存」。
                .child(actions_row(
                    &p,
                    error,
                    status,
                    vec![
                        cancel_button(panel.clone(), root.clone(), &p).into_any_element(),
                        save_button(panel, action_id, editor, store, root, &p).into_any_element(),
                    ],
                )),
            // 任务内容只用于对照查看：不写库，收起面板即可。
            NoteTab::Content => card
                .child(content_view(task_description.as_deref(), &p))
                .child(actions_row(
                    &p,
                    error,
                    status,
                    vec![close_button(panel, root, &p).into_any_element()],
                )),
        }
    }
}

/// 「任务内容 / 备注」切换按钮行。
fn note_tabs(palette: &Palette, panel: &Entity<NotePanel>, active: NoteTab) -> impl IntoElement {
    let mut row = div().flex().gap_1();
    for (tab, label, id) in NoteTab::ALL {
        let panel = panel.clone();
        row = row.child(
            div()
                .id(id)
                .soft_button(palette, tab == active)
                .child(label)
                .on_click(move |_ev, _window, cx| {
                    panel.update(cx, |this, cx| {
                        if this.tab != tab {
                            this.tab = tab;
                            cx.notify();
                        }
                    });
                }),
        );
    }
    row
}

/// 任务内容分区：来源任务的富内容描述，只读，边写备注边对照。
fn content_view(description: Option<&str>, palette: &Palette) -> impl IntoElement {
    let empty = description.is_none_or(|desc| desc.trim().is_empty());
    div()
        .id("note-content")
        .flex()
        .flex_col()
        .gap_1()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .child(div().section_title(palette).child("任务内容（只读）"))
        .child(
            div()
                .id("note-content-body")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .rounded_md()
                .border_1()
                .border_color(palette.border)
                .px_3()
                .py_2()
                .text_size(TEXT_SM)
                .when(empty, |this| {
                    this.child(
                        div()
                            .text_color(palette.text_muted2)
                            .child("这个任务还没有内容。"),
                    )
                })
                .when(!empty, |this| {
                    this.child(render_rich_text(description.unwrap_or_default(), palette))
                }),
        )
}

/// 底部操作行：左侧是错误 / 已保存提示，右侧由调用方给出按钮。
fn actions_row(
    palette: &Palette,
    error: Option<String>,
    status: Option<String>,
    buttons: Vec<AnyElement>,
) -> impl IntoElement {
    div()
        .id("note-actions")
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w(px(0.))
                .when_some(error, |this, msg| {
                    this.child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(palette.danger_fg)
                            .child(msg),
                    )
                })
                .when_some(status, |this, msg| {
                    this.child(
                        div()
                            .id("note-status")
                            .text_size(TEXT_SM)
                            .text_color(palette.success)
                            .child(msg),
                    )
                }),
        )
        .children(buttons)
}

/// 工具栏里的媒体按钮：图片 / 音频 / 视频，接在格式按钮之后。
fn media_buttons(panel: &Entity<NotePanel>, palette: &Palette) -> Vec<AnyElement> {
    vec![
        media_button(
            "ins-image",
            "图片",
            MediaKind::Image,
            panel.clone(),
            palette,
        )
        .into_any_element(),
        media_button(
            "ins-audio",
            "音频",
            MediaKind::Audio,
            panel.clone(),
            palette,
        )
        .into_any_element(),
        media_button(
            "ins-video",
            "视频",
            MediaKind::Video,
            panel.clone(),
            palette,
        )
        .into_any_element(),
    ]
}

/// 「编辑 / 阅读」切换，对应 Obsidian 的编辑与阅读模式。
fn view_switch(palette: &Palette, panel: &Entity<NotePanel>, view: NoteView) -> impl IntoElement {
    let panel = panel.clone();
    rich_editor::view_switch(
        palette,
        view == NoteView::Reading,
        move |reading, _window, cx| {
            let target = if reading {
                NoteView::Reading
            } else {
                NoteView::Edit
            };
            panel.update(cx, |this, cx| {
                this.view = target;
                cx.notify();
            });
        },
    )
}

/// 「图片 / 音频 / 视频」按钮：点开后选择从本地插入或从 S3 存储插入。
///
/// 文件选择走 gpui 的平台异步对话框：在点击回调里同步调起系统模态框会重入
/// 输入事件分发（`dispatch_event` 可变借用未释放），必崩。
fn media_button(
    id: &'static str,
    label: &'static str,
    kind: MediaKind,
    panel: Entity<NotePanel>,
    palette: &Palette,
) -> impl IntoElement {
    let local_panel = panel.clone();
    let s3_panel = panel;
    Button::new(id)
        .ghost()
        .small()
        .label(label)
        .text_color(palette.text_muted2)
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _window, _cx| {
            menu.item(PopupMenuItem::new("从本地插入").on_click({
                let panel = local_panel.clone();
                move |_ev, window, cx| {
                    let panel = panel.clone();
                    let receiver = cx.prompt_for_paths(PathPromptOptions {
                        files: true,
                        directories: false,
                        multiple: false,
                        prompt: Some(format!("选择要插入的{label}").into()),
                    });
                    window
                        .spawn(cx, async move |cx| {
                            let Ok(Ok(Some(mut paths))) = receiver.await else {
                                return;
                            };
                            let Some(path) = paths.pop() else {
                                return;
                            };
                            panel
                                .update_in(cx, |this, window, cx| {
                                    this.insert_media(&path, window, cx);
                                })
                                .ok();
                        })
                        .detach();
                }
            }))
            .item(PopupMenuItem::new("从 S3 存储插入").on_click({
                let panel = s3_panel.clone();
                move |_ev, window, cx| {
                    panel.update(cx, |this, cx| {
                        this.open_s3_picker(kind, window, cx);
                    });
                }
            }))
        })
}

/// 「取消」按钮：清掉本次插入的媒体并收起面板。
fn cancel_button(
    panel: Entity<NotePanel>,
    root: Entity<MinActionApp>,
    palette: &Palette,
) -> impl IntoElement {
    dismiss_button("note-cancel", "取消", panel, root, palette)
}

/// 「关闭」按钮：任务内容分区只看不写，收起面板即可。
fn close_button(
    panel: Entity<NotePanel>,
    root: Entity<MinActionApp>,
    palette: &Palette,
) -> impl IntoElement {
    dismiss_button("note-close", "关闭", panel, root, palette)
}

/// 收起面板的按钮：先丢弃本次插入的媒体，再关掉面板。
fn dismiss_button(
    id: &'static str,
    label: &'static str,
    panel: Entity<NotePanel>,
    root: Entity<MinActionApp>,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .id(id)
        .tone_button(palette, Tone::Neutral)
        .px_3()
        .child(label)
        .on_click(move |_ev, _window, cx| {
            panel.update(cx, |this, cx| {
                this.discard_inserted();
                cx.notify();
            });
            root.update(cx, |root, cx| {
                root.close_note_panel();
                cx.notify();
            });
        })
}

/// 「保存」按钮：写回备注并刷新列表；成功、失败都在面板内给出提示。
///
/// 成功保留面板（方便继续写）并显示「已保存」；失败显示可执行的错误文案，
/// 提示在下次编辑内容时自动收起。
fn save_button(
    panel: Entity<NotePanel>,
    action_id: ActionId,
    editor: Entity<RichEditor>,
    store: Arc<Store>,
    root: Entity<MinActionApp>,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .id("note-save")
        .test_support()
        .tone_button(palette, Tone::Primary)
        .px_3()
        .child("保存")
        .on_click(move |_ev, _window, cx| {
            let note = editor.read(cx).value(cx);
            match save_note(&store, action_id, &note) {
                Ok(()) => {
                    panel.update(cx, |this, cx| {
                        this.prune_inserted(&note);
                        this.error = None;
                        cx.notify();
                    });
                    let refreshed = root.update(cx, |root, cx| {
                        let result = root.refresh_todo_data();
                        cx.notify();
                        result
                    });
                    panel.update(cx, |this, cx| {
                        match refreshed {
                            Ok(()) => this.status = Some(NOTE_SAVED.to_owned()),
                            // 备注已经写进去了，只是列表没跟上：如实说清，别报「保存失败」。
                            Err(error) => {
                                this.error = Some(format!("已保存，但刷新待办列表失败：{error}"));
                            }
                        }
                        cx.notify();
                    });
                }
                Err(message) => panel.update(cx, |this, cx| {
                    this.error = Some(message);
                    this.status = None;
                    cx.notify();
                }),
            }
        })
}

/// 保存成功的提示文案。
pub(crate) const NOTE_SAVED: &str = "已保存";

/// 把备注写库，失败时转成面板里能直接展示的文案。
///
/// 抽出来是为了在无头测试里跑通「成功 / 失败都有提示」两条路径。
///
/// # Errors
///
/// 备注超长、含非法控制字符或行动不存在时返回可展示的错误文案。
pub(crate) fn save_note(store: &Store, action_id: ActionId, note: &str) -> Result<(), String> {
    store
        .set_action_note(action_id, note)
        .map_err(|error| format_note_error(&error))
}

/// 把写备注失败的错误转成面板内的可读文案。
pub(crate) fn format_note_error(e: &DomainError) -> String {
    format!("保存失败：{e}")
}

#[cfg(test)]
mod tests;
