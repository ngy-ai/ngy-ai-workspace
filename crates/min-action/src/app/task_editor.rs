//! 任务内容对话框（Phase 3 / T011 / 018）。
//!
//! 以独立 gpui 视图渲染一个居中的任务编辑面板：可编辑名称、预计耗时（分钟）与
//! 富文本内容（与备注页共用 [`rich_editor`] 的 Markdown 编辑器）。内容里的图片、
//! 音频、视频从工具栏插入：文件拷进 `data_dir/task_content/<task_id>/` 并写库，
//! 正文里落地为 `!image[...]` 之类的引用，下方预览即可直接看/播。
//! 取消时删掉本次插入的媒体，保存时清掉正文里已删掉的引用对应的记录与文件。
//! 频率只读展示，其编辑走独立的频率对话框（T014）。保存把字段写回 `Store`，
//! 并通知根视图 `reload()` 后关闭本对话框。
//!
//! 表单占满任务页右侧整块高度：名称、耗时、频率与按钮按内容占位，内容编辑区吃掉
//! 剩余高度，窗口缩放 / 最大化还原时随父容器自动重算。

use std::path::Path;
use std::sync::Arc;

use crate::palette::Palette;
use gpui::{Context, Entity, PathPromptOptions, Render, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::media_player::MediaPlayer;
use super::rich_content::{MediaUi, media_marker, render_document};
use super::rich_editor::{self, RichEditor};
use super::style::{SurfaceExt, TEXT_SM, TEXT_XL};
use crate::app::MinActionApp;
use crate::model::{Frequency, MediaKind, Task, TaskId, TaskMedia, TaskMediaId};
use crate::store::Store;

/// 内容区的两种视图：写源码（带实时样式）与看渲染结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContentView {
    /// 编辑 Markdown 源码。
    Edit,
    /// 只读渲染结果，媒体可直接播放。
    Reading,
}

/// 任务内容编辑器视图。
pub struct TaskEditor {
    task_id: TaskId,
    store: Arc<Store>,
    root: Entity<MinActionApp>,
    name: Entity<InputState>,
    estimated_minutes: Entity<InputState>,
    description: Entity<RichEditor>,
    /// 内容区当前是编辑还是阅读。
    view: ContentView,
    /// 内容里媒体的应用内播放器。
    player: Entity<MediaPlayer>,
    frequency: Frequency,
    /// 本次编辑插入的媒体；取消时删掉，保存时清理正文已不再引用的。
    inserted: Vec<TaskMedia>,
    /// 插入媒体失败之类的可展示错误。
    error: Option<String>,
}

impl TaskEditor {
    /// 构造编辑器；用任务当前值初始化各输入状态。
    pub fn new(
        task: &Task,
        store: Arc<Store>,
        root: Entity<MinActionApp>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|c| InputState::new(window, c).default_value(task.name.as_str()));
        let description = cx.new(|c| {
            RichEditor::new(
                window,
                c,
                task.description.as_deref().unwrap_or(""),
                rich_editor::PLACEHOLDER,
            )
        });
        // 内容一变就重绘，下面的「内容预览」才跟着更新。
        let desc_state = description.read(cx).state();
        cx.subscribe(&desc_state, |_, _state, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        let est = task
            .estimated_minutes
            .map(|m| m.to_string())
            .unwrap_or_default();
        let estimated_minutes = cx.new(|c| InputState::new(window, c).default_value(est.as_str()));
        let player = cx.new(|_| MediaPlayer::new());
        // 播放器状态变化（进度、暂停、停止、错误）要带动对话框重绘。
        cx.observe(&player, |_, _, cx| cx.notify()).detach();
        Self {
            task_id: task.id,
            store,
            root,
            name,
            estimated_minutes,
            description,
            view: ContentView::Edit,
            player,
            frequency: task.frequency,
            inserted: Vec::new(),
            error: None,
        }
    }

    /// 由频率对话框回写新的生成频率（保存时再统一写库）。
    pub(crate) fn set_frequency(&mut self, frequency: Frequency, cx: &mut Context<Self>) {
        self.frequency = frequency;
        cx.notify();
    }

    /// 本条任务的内容媒体目录：`<data_dir>/task_content/<task_id>/`。
    fn media_dir(&self) -> std::path::PathBuf {
        self.store
            .data_dir()
            .join("task_content")
            .join(self.task_id.0.to_string())
    }

    /// 选择文件后插入媒体：复制、写库，再把引用插到光标处（保证独占一行）。
    fn insert_media(&mut self, source: &Path, window: &mut Window, cx: &mut Context<Self>) {
        match add_media_file(&self.store, self.task_id, source) {
            Ok(media) => {
                let marker = media_marker(media.kind, &media.original_name, &media.file_name);
                let state = self.description.read(cx).state();
                state.update(cx, |state, cx| {
                    let text = append_marker(&state.value(), &marker);
                    state.insert(text, window, cx);
                });
                self.inserted.push(media);
                self.error = None;
            }
            Err(error) => self.error = Some(format!("插入媒体失败：{error}")),
        }
        cx.notify();
    }

    /// 取消编辑：本次插入的媒体一个都没保存，记录与文件一起删掉，不留孤儿附件。
    fn discard_inserted(&mut self) {
        for media in std::mem::take(&mut self.inserted) {
            remove_media_file(&self.store, self.task_id, media.id);
        }
    }

    /// 保存后清理：正文里已删掉的媒体引用不再保留记录与文件。
    ///
    /// 只处理本次插入的媒体，既往内容里的附件不受影响。
    fn prune_inserted(&mut self, content: &str) {
        for media in std::mem::take(&mut self.inserted) {
            if content.contains(&media.file_name) {
                continue;
            }
            remove_media_file(&self.store, self.task_id, media.id);
        }
    }
}

impl Render for TaskEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let task_id = self.task_id;
        let p = Palette::from_cx(cx);
        let root = self.root.clone();
        let entity = cx.entity().clone();
        let name_state = self.name.clone();
        let est_state = self.estimated_minutes.clone();
        let desc_editor = self.description.clone();
        let desc_state = self.description.read(cx).state();
        let desc_preview = self.description.read(cx).value(cx);
        let store = self.store.clone();
        let frequency_label = self.frequency.label();
        let media_ui = MediaUi {
            dir: self.media_dir(),
            player: self.player.clone(),
            state: self.player.read(cx).snapshot(),
            frame: self.player.read(cx).frame(),
            preview: self.player.read(cx).preview_frame(),
            stage_width: self.player.read(cx).stage_width(),
        };
        let error = self.error.clone().or_else(|| {
            self.player
                .read(cx)
                .error()
                .map(std::string::ToString::to_string)
        });
        let reading = self.view == ContentView::Reading;
        // 编辑态是带实时样式的源码，阅读态是渲染结果（媒体可播放）。
        let content_body: AnyElement = if reading {
            reading_body(&p, &desc_preview, &media_ui)
        } else {
            rich_editor::editor_box(
                &p,
                &desc_state,
                desc_editor.clone(),
                None,
                media_buttons(&entity, &p),
            )
            .into_any_element()
        };

        // 内嵌在任务页右侧：宽高都铺满右侧整块，内容编辑区吃掉剩余高度。
        div()
            .id("task-editor")
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .flex_1()
            .min_h(px(0.))
            // 窗口收窄时这一列要能跟着变窄，标题行里的空白才会先被吃掉。
            .min_w(px(0.))
            .p_4()
            .surface_card(&p)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .min_w(px(0.))
                    .child(div().truncate().text_size(TEXT_XL).child("任务内容"))
                    // 顶部给一个取消：内容长到要滚动时不必再滚到底部才能退出。
                    .child(cancel_button(
                        "editor-cancel-top",
                        entity.clone(),
                        root.clone(),
                    )),
            )
            .child(field("名称", Input::new(&name_state)))
            .child(field("预计耗时（分钟）", Input::new(&est_state)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .min_w(px(0.))
                            .child(div().truncate().text_size(TEXT_SM).child("内容"))
                            .child(rich_editor::view_switch(&p, reading, {
                                let editor = entity.clone();
                                move |to_reading, _window, cx| {
                                    let view = if to_reading {
                                        ContentView::Reading
                                    } else {
                                        ContentView::Edit
                                    };
                                    editor.update(cx, |this, cx| {
                                        this.view = view;
                                        cx.notify();
                                    });
                                }
                            })),
                    )
                    .child(content_body),
            )
            .when_some(error, |this, msg| {
                this.child(div().text_size(TEXT_SM).text_color(p.danger_fg).child(msg))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .min_w(px(0.))
                    // 一行放不下时按钮整体换到下一行，而不是把右边界顶出去。
                    .child(
                        div()
                            .min_w(px(0.))
                            .child(format!("频率：{frequency_label}")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .gap_2()
                            .child(Button::new("edit-frequency").label("编辑").on_click({
                                let root = root.clone();
                                let entity = entity.clone();
                                let current = self.frequency;
                                move |_ev, window, cx| {
                                    root.update(cx, |root, cx| {
                                        let app_entity = cx.entity().clone();
                                        root.open_frequency_dialog(
                                            app_entity,
                                            entity.clone(),
                                            current,
                                            window,
                                            cx,
                                        );
                                        cx.notify();
                                    });
                                }
                            }))
                            .child(Button::new("reset-progress").label("重置进度").on_click({
                                let root = root.clone();
                                let task_id = self.task_id;
                                move |_ev, window, cx| {
                                    root.update(cx, |root, cx| {
                                        let app_entity = cx.entity().clone();
                                        root.open_reset_dialog(app_entity, task_id, window, cx);
                                        cx.notify();
                                    });
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .justify_end()
                    .child(cancel_button("editor-cancel", entity.clone(), root.clone()))
                    .child(save_button(
                        task_id,
                        EditFields {
                            name: name_state,
                            est: est_state,
                            desc: desc_editor,
                        },
                        entity,
                        store,
                        root,
                        self.frequency,
                        &p,
                    )),
            )
    }
}

/// 把媒体引用接到正文末尾：引用必须独占一行，否则渲染时会被当成普通文字。
fn append_marker(content: &str, marker: &str) -> String {
    let prefix = if content.is_empty() || content.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    format!("{content}{prefix}{marker}\n")
}

/// 阅读态：渲染结果的只读展示，占满编辑区同样的剩余高度，内容超长时自己滚动。
fn reading_body(palette: &Palette, content: &str, media: &MediaUi) -> AnyElement {
    div()
        .id("task-content-reading")
        .flex_1()
        .w_full()
        .min_h(px(0.))
        .overflow_y_scroll()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .p_2()
        .when(content.trim().is_empty(), |this| {
            this.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(palette.text_muted2)
                    .child("还没有内容，切回「编辑」写点什么。"),
            )
        })
        .child(render_document(content, Some(media), palette))
        .into_any_element()
}

/// 一个「标签 + 输入控件」的纵向组合。
fn field(label: &'static str, input: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_size(TEXT_SM).child(label))
        .child(input)
}

/// 工具栏里的媒体按钮：图片 / 音频 / 视频，接在格式按钮之后。
fn media_buttons(editor: &Entity<TaskEditor>, palette: &Palette) -> Vec<AnyElement> {
    vec![
        media_button("ins-image", "图片", editor.clone(), palette).into_any_element(),
        media_button("ins-audio", "音频", editor.clone(), palette).into_any_element(),
        media_button("ins-video", "视频", editor.clone(), palette).into_any_element(),
    ]
}

/// 「图片 / 音频 / 视频」按钮：选文件后复制进任务目录并把引用插到光标处。
///
/// 文件选择走 gpui 的平台异步对话框：在点击回调里同步调起系统模态框会重入
/// 输入事件分发（`dispatch_event` 可变借用未释放），必崩。
fn media_button(
    id: &'static str,
    label: &'static str,
    editor: Entity<TaskEditor>,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .id(id)
        .soft_button(palette, false)
        .child(label)
        .on_click(move |_ev, window, cx| {
            let editor = editor.clone();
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
                    editor
                        .update_in(cx, |this, window, cx| this.insert_media(&path, window, cx))
                        .ok();
                })
                .detach();
        })
}

/// 把文件拷入本任务媒体目录并写库记录，返回新建的媒体记录。
///
/// 抽成自由函数，便于在无 GPU 的测试中直接验证「拷文件 + 写库」闭环。
pub(crate) fn add_media_file(
    store: &Store,
    task_id: TaskId,
    src: &Path,
) -> anyhow::Result<TaskMedia> {
    let media_dir = store
        .data_dir()
        .join("task_content")
        .join(task_id.0.to_string());
    std::fs::create_dir_all(&media_dir).map_err(|e| anyhow::anyhow!("创建媒体目录失败：{e}"))?;
    let original_name = src
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("媒体")
        .to_string();
    let ext = src
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let kind = MediaKind::from_path(src);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let file_name = if ext.is_empty() {
        format!("m{nanos}")
    } else {
        format!("m{nanos}.{ext}")
    };
    std::fs::copy(src, media_dir.join(&file_name))
        .map_err(|e| anyhow::anyhow!("拷贝媒体文件失败：{e}"))?;
    let byte_size = std::fs::metadata(media_dir.join(&file_name))?.len();
    store
        .add_task_media(task_id, kind, &file_name, &original_name, byte_size)
        .map_err(|e| anyhow::anyhow!("记录媒体元数据失败：{e}"))
}

/// 删除一段媒体：先删库记录（得到文件名），再清磁盘文件。出错时记录日志。
///
/// 抽成自由函数，便于在无 GPU 的测试中直接验证「删库 + 删文件」闭环。
pub(crate) fn remove_media_file(store: &Store, task_id: TaskId, media_id: TaskMediaId) {
    match store.delete_task_media(media_id) {
        Ok(media) => {
            let path = store
                .data_dir()
                .join("task_content")
                .join(task_id.0.to_string())
                .join(&media.file_name);
            if let Err(e) = std::fs::remove_file(&path) {
                tracing::warn!("删除媒体磁盘文件失败（记录已移除）：{path:?}：{e}");
            }
        }
        Err(e) => tracing::error!("删除媒体记录失败：{e}"),
    }
}

/// 「取消」按钮：删掉本次插入的媒体并关闭表单。
///
/// 顶部与底部各放一个，`id` 必须不同，否则两个按钮会共用同一份交互状态。
fn cancel_button(
    id: &'static str,
    editor: Entity<TaskEditor>,
    root: Entity<MinActionApp>,
) -> impl IntoElement {
    div()
        .id(id)
        .px_3()
        .py_1()
        .flex_shrink_0()
        .cursor_pointer()
        .rounded_md()
        .child("取消")
        .on_click(move |_ev, _window, cx| {
            editor.update(cx, |this, cx| {
                this.discard_inserted();
                cx.notify();
            });
            root.update(cx, |root, cx| {
                root.close_editor();
                cx.notify();
            });
        })
}

/// 任务编辑器里的三个输入控件句柄，打包以控制函数参数数量。
struct EditFields {
    name: Entity<InputState>,
    est: Entity<InputState>,
    desc: Entity<RichEditor>,
}

/// 「保存」按钮：写回数据后清理未引用的媒体并关闭。
fn save_button(
    task_id: TaskId,
    fields: EditFields,
    editor: Entity<TaskEditor>,
    store: Arc<Store>,
    root: Entity<MinActionApp>,
    frequency: Frequency,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .id("editor-save")
        .px_3()
        .py_1()
        .flex_shrink_0()
        .cursor_pointer()
        .rounded_md()
        .bg(palette.raised)
        .child("保存")
        .on_click(move |_ev, _window, cx| {
            let name = fields.name.read(cx).value().trim().to_string();
            let description = fields.desc.read(cx).value(cx).trim().to_string();
            let estimated = fields.est.read(cx).value().trim().parse::<u16>().ok();
            let _ = apply_edits(&store, task_id, &name, &description, estimated, frequency);
            editor.update(cx, |this, _cx| this.prune_inserted(&description));
            root.update(cx, |root, cx| {
                let _ = root.reload();
                root.close_editor();
                cx.notify();
            });
        })
}

/// 把任务编辑结果写回 `Store`：重命名、设内容、设预计耗时、设频率。
///
/// 抽成自由函数，便于在无 GPU 的单元/集成测试中直接验证写回逻辑。
pub(crate) fn apply_edits(
    store: &Store,
    task_id: TaskId,
    name: &str,
    description: &str,
    estimated_minutes: Option<u16>,
    frequency: Frequency,
) -> anyhow::Result<()> {
    store.rename_task(task_id, name)?;
    store.set_task_description(task_id, description)?;
    store.update_task_estimated_minutes(task_id, estimated_minutes)?;
    store.update_task_frequency(task_id, frequency)?;
    Ok(())
}

#[cfg(test)]
mod tests;
