//! S3 媒体选择对话框：从当前 S3 存储（内嵌或远程）中挑选图片 / 音频 / 视频插入备注。
//!
//! 对象列表在后台读取，按媒体类型与搜索词过滤；确认后把对象下载到临时文件、
//! 校验并复制进当前行动的附件目录，再写库并通知备注面板插入引用。

use std::sync::Arc;

use gpui::{Context, Entity, Render, WeakEntity, Window};
use gpui_kit::component::{
    Disableable as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
    spinner::Spinner,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::note_panel::{self, NotePanel};
use super::storage_dialog::format_bytes;
use super::style::{TEXT_MD, TEXT_SM, TEXT_XL, TEXT_XS, field_label};
use crate::app::MinActionApp;
use crate::attachment::RemoteMediaObject;
use crate::model::{ActionId, MediaKind};
use crate::palette::Palette;
use crate::store::Store;

/// S3 媒体选择对话框。
pub(crate) struct S3MediaDialog {
    /// 插入成功后要回写的备注面板；面板关闭后无法升级，插入结果会被清理。
    panel: WeakEntity<NotePanel>,
    action_id: ActionId,
    kind: MediaKind,
    store: Arc<Store>,
    root: Entity<MinActionApp>,
    search: Entity<InputState>,
    objects: Vec<RemoteMediaObject>,
    selected: Option<String>,
    loading: bool,
    loaded: bool,
    inserting: bool,
    error: Option<String>,
    revision: u64,
    _subscriptions: Vec<Subscription>,
}

impl S3MediaDialog {
    pub(crate) fn new(
        panel: WeakEntity<NotePanel>,
        action_id: ActionId,
        kind: MediaKind,
        store: Arc<Store>,
        root: Entity<MinActionApp>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("搜索 S3 对象键…"));
        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        let mut dialog = Self {
            panel,
            action_id,
            kind,
            store,
            root,
            search,
            objects: Vec::new(),
            selected: None,
            loading: true,
            loaded: false,
            inserting: false,
            error: None,
            revision: 0,
            _subscriptions: subscriptions,
        };
        dialog.load_media(cx);
        dialog
    }

    /// 在后台读取 S3 中与当前媒体类型相符的对象。
    fn load_media(&mut self, cx: &mut Context<Self>) {
        self.revision = self.revision.wrapping_add(1);
        let revision = self.revision;
        self.loading = true;
        self.loaded = false;
        self.objects.clear();
        self.selected = None;
        self.error = None;
        let Some(backend) = self.store.attachment_backend() else {
            self.loading = false;
            self.loaded = false;
            self.error = Some("S3 存储尚未初始化，无法从 S3 插入".to_owned());
            return;
        };
        let kind = self.kind;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { backend.list_remote_media(kind) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.revision != revision {
                    return;
                }
                this.loading = false;
                match result {
                    Ok(objects) => {
                        this.objects = objects;
                        this.error = None;
                        this.loaded = true;
                    }
                    Err(error) => {
                        this.loaded = false;
                        this.error = Some(format!("读取 S3 存储失败：{error}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 当前搜索词筛出的对象。
    fn filtered_objects(&self, query: &str) -> Vec<RemoteMediaObject> {
        let needle = query.trim().to_lowercase();
        self.objects
            .iter()
            .filter(|object| matches_query(object, &needle))
            .cloned()
            .collect()
    }

    /// 选中一行：再次点击同一条时保持选中。
    fn select(&mut self, key: String, cx: &mut Context<Self>) {
        self.selected = Some(key);
        self.error = None;
        cx.notify();
    }

    /// 把选中的 S3 对象下载并插入到当前待办备注。
    fn insert_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inserting {
            return;
        }
        let Some(key) = self.selected.clone() else {
            self.error = Some("请先选择一个媒体对象".to_owned());
            cx.notify();
            return;
        };
        let Some(object) = self
            .objects
            .iter()
            .find(|object| object.key == key)
            .cloned()
        else {
            return;
        };
        let store = self.store.clone();
        let action_id = self.action_id;
        let panel = self.panel.clone();
        let dialog = cx.entity().downgrade();
        let root = self.root.clone();
        self.inserting = true;
        self.error = None;
        cx.notify();

        window
            .spawn(cx, async move |cx| {
                let store_for_task = store.clone();
                let object_for_task = object.clone();
                let result = cx
                    .background_spawn(async move {
                        let attachments = store_for_task.attachment_store();
                        note_panel::media::insert_media_from_s3(
                            &store_for_task,
                            &attachments,
                            action_id,
                            &object_for_task,
                        )
                    })
                    .await;
                let dialog_alive = dialog.upgrade().is_some();
                let mut close_dialog = false;
                match result {
                    Ok(inserted) => {
                        let mut pending = Some(inserted);
                        if dialog_alive && let Some(panel) = panel.upgrade() {
                            let _ = panel.update_in(cx, |panel, window, cx| {
                                if let Some(inserted) = pending.take() {
                                    panel.apply_inserted_media(inserted, window, cx);
                                }
                            });
                        }
                        if let Some(inserted) = pending {
                            // 对话框或备注面板已关闭：不留下没有引用的附件。
                            let attachments = store.attachment_store();
                            note_panel::media::discard_media(
                                &store,
                                &attachments,
                                action_id,
                                &[inserted],
                            );
                        }
                        close_dialog = true;
                    }
                    Err(error) => {
                        if dialog_alive {
                            let _ = dialog.update(cx, |this, cx| {
                                this.inserting = false;
                                this.error = Some(format!("插入媒体失败：{error}"));
                                cx.notify();
                            });
                        }
                    }
                }
                if dialog_alive && close_dialog {
                    let dialog_id = dialog.entity_id();
                    let _ = root.update(cx, |root, cx| {
                        root.close_s3_media_dialog(dialog_id);
                        cx.notify();
                    });
                }
            })
            .detach();
    }
}

/// 对象是否命中搜索词：匹配文件名或完整对象键，忽略大小写。
fn matches_query(object: &RemoteMediaObject, needle: &str) -> bool {
    needle.is_empty()
        || object.file_name.to_lowercase().contains(needle)
        || object.key.to_lowercase().contains(needle)
}

impl Render for S3MediaDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::from_cx(cx);
        let entity = cx.entity().clone();
        let query = self.search.read(cx).value().to_string();
        let filtered = self.filtered_objects(&query);
        let kind_label = self.kind.label();
        let selected = self.selected.clone();
        let loading = self.loading;
        let loaded = self.loaded;
        let inserting = self.inserting;
        let error = self.error.clone();
        let selected_visible = selected
            .as_deref()
            .is_some_and(|key| filtered.iter().any(|object| object.key == key));
        let can_insert = selected_visible && !inserting;
        let root = self.root.clone();

        let list: AnyElement = if loading {
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap_2()
                .py_8()
                .text_size(TEXT_SM)
                .text_color(p.text_muted2)
                .child(Spinner::new())
                .child("正在读取 S3 存储…")
                .into_any_element()
        } else if !loaded {
            div()
                .py_8()
                .text_center()
                .text_size(TEXT_SM)
                .text_color(p.danger_fg)
                .child(
                    error
                        .clone()
                        .unwrap_or_else(|| "读取 S3 存储失败".to_owned()),
                )
                .into_any_element()
        } else if self.objects.is_empty() {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_1()
                .py_8()
                .child(
                    div()
                        .text_size(TEXT_MD)
                        .text_color(p.text_muted2)
                        .child(format!("S3 存储里还没有可插入的{kind_label}")),
                )
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(p.text_muted)
                        .child(format!(
                            "先从本地插入一次{kind_label}，它会自动保存到 S3 存储。"
                        )),
                )
                .into_any_element()
        } else if filtered.is_empty() {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_1()
                .py_8()
                .child(
                    div()
                        .text_size(TEXT_MD)
                        .text_color(p.text_muted2)
                        .child("没有匹配的对象"),
                )
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(p.text_muted)
                        .child("换个关键词，或清空搜索框查看全部。"),
                )
                .into_any_element()
        } else {
            div()
                .id("s3-media-list")
                .flex()
                .flex_col()
                .gap_1()
                .max_h(px(300.))
                .overflow_y_scroll()
                .children(filtered.into_iter().enumerate().map(|(index, object)| {
                    let is_selected = selected.as_deref() == Some(object.key.as_str());
                    let key = object.key.clone();
                    let select_entity = entity.clone();
                    let double_click_entity = entity.clone();
                    let double_click_key = object.key.clone();
                    div()
                        .id(format!("s3-media-row-{index}"))
                        .test_support()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .border_1()
                        .border_color(if is_selected { p.accent } else { p.border })
                        .when(is_selected, |this| this.bg(p.selected))
                        .cursor_pointer()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .flex_1()
                                .min_w(px(0.))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(TEXT_MD)
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(object.file_name.clone()),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(TEXT_XS)
                                        .text_color(p.text_muted2)
                                        .child(object.key.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(TEXT_XS)
                                .text_color(p.text_muted2)
                                .child(format_bytes(object.byte_size)),
                        )
                        .on_click(move |event: &ClickEvent, window, cx| {
                            if event.click_count() >= 2 {
                                double_click_entity.update(cx, |this, cx| {
                                    this.select(double_click_key.clone(), cx);
                                    this.insert_selected(window, cx);
                                });
                            } else {
                                select_entity.update(cx, |this, cx| this.select(key.clone(), cx));
                            }
                        })
                }))
                .into_any_element()
        };

        div()
            .id("s3-media-dialog")
            .test_support()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .w(px(520.))
            .max_w_full()
            .child(
                div()
                    .text_size(TEXT_XL)
                    .font_weight(FontWeight::BOLD)
                    .child(format!("从 S3 存储插入{kind_label}")),
            )
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(p.text_muted2)
                    .child(format!(
                        "选择一个 S3 存储中的{kind_label}，插入到当前待办备注。"
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(field_label("搜索", &p))
                    .child(Input::new(&self.search)),
            )
            .child(list)
            .when_some(error.filter(|_| loaded), |this, message| {
                this.child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(p.danger_fg)
                        .child(message),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(TEXT_XS)
                            .text_color(p.text_muted2)
                            .when(!loading && loaded, |this| {
                                this.child(format!(
                                    "共 {} 个可插入的{kind_label}",
                                    filtered_count(&self.objects, &query)
                                ))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .gap_2()
                            .child(
                                Button::new("s3-media-cancel")
                                    .label("取消")
                                    .ghost()
                                    .disabled(inserting)
                                    .on_click(move |_ev, _window, cx| {
                                        root.update(cx, |root, cx| {
                                            root.close_dialog();
                                            cx.notify();
                                        });
                                    }),
                            )
                            .child(
                                Button::new("s3-media-insert")
                                    .label(if inserting {
                                        "正在插入…"
                                    } else {
                                        "插入"
                                    })
                                    .primary()
                                    .loading(inserting)
                                    .disabled(!can_insert)
                                    .on_click(cx.listener(|this, _ev, window, cx| {
                                        this.insert_selected(window, cx);
                                    })),
                            ),
                    ),
            )
    }
}

/// 当前搜索词下的对象数量；列表里已过滤过一遍，这里只为展示计数。
fn filtered_count(objects: &[RemoteMediaObject], query: &str) -> usize {
    let needle = query.trim().to_lowercase();
    objects
        .iter()
        .filter(|object| matches_query(object, &needle))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn sample(key: &str, kind: MediaKind) -> RemoteMediaObject {
        let file_name = key.rsplit('/').next().unwrap_or(key).to_owned();
        RemoteMediaObject {
            key: key.to_owned(),
            file_name,
            byte_size: 1024,
            etag: "etag".to_owned(),
            kind,
        }
    }

    #[test]
    fn query_matches_file_name_or_full_key_case_insensitively() {
        let objects = [
            sample("min-action/attachments/1/Photo.PNG", MediaKind::Image),
            sample("min-action/attachments/2/录音.mp3", MediaKind::Audio),
            sample("min-action/task_content/3/演示.mp4", MediaKind::Video),
        ];
        assert_eq!(filtered_count(&objects, ""), 3);
        assert_eq!(filtered_count(&objects, "photo"), 1);
        assert_eq!(filtered_count(&objects, "ATTACHMENTS/2"), 1);
        assert_eq!(filtered_count(&objects, "演示"), 1);
        assert_eq!(filtered_count(&objects, "missing"), 0);
    }
}
