//! S3 对象浏览面板。
//!
//! 左侧按目录浏览当前存储（内嵌 S3 或远程 S3）中的对象，支持搜索全部对象键；
//! 右侧展示选中对象的元数据与内容预览（文本 / 十六进制 / 图片 / 音频 / 视频），
//! 并可下载到本地。音频与视频复用备注页的播放器卡片：内嵌模式直接读取本机文件，
//! 远程模式按需下载到临时缓存后播放；超过 50 MB 的音频 / 视频在点击播放时才下载。
//!
//! 对象列表一次性列举当前前缀下的全部对象元数据，目录与搜索都在内存里派生：
//! 对桌面端的应用数据规模足够快，也能让目录切换与搜索即时响应。真正的对象内容
//! 只在选中对象时才按需读取：文本与二进制只取开头一段，图片限制 8 MB，音频与视频
//! 在内嵌模式下直接读取本机文件、远程模式下按需下载到临时缓存后交给播放器。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IndexPath, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    list::{List, ListDelegate, ListEvent, ListItem, ListState},
    notification::Notification,
    resizable::{ResizableState, h_resizable, resizable_panel},
    spinner::Spinner,
    tag::Tag,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;
use ngy_min_action::app::{MediaPreview, PlayGate};
use ngy_min_action::model::MediaKind;
use sha2::{Digest as _, Sha256};

use crate::s3::client::ObjectInfo;
use crate::s3::config::S3Config;
use crate::s3::format_bytes;
use crate::s3::sync::{Mode, StorageManager};
use crate::shared::text::{copyable, copyable_as};

/// 左侧列表栏的默认宽度。
const LIST_WIDTH: f32 = 340.;
/// 左侧列表栏能拖到的范围。
const LIST_MIN_WIDTH: f32 = 260.;
const LIST_MAX_WIDTH: f32 = 560.;

/// 文本预览最多读取的字节数。
const TEXT_PREVIEW_LIMIT: usize = 64 * 1024;
/// 二进制预览最多读取的字节数。
const BINARY_PREVIEW_LIMIT: usize = 2 * 1024;
/// 图片预览允许的最大对象大小。
const IMAGE_PREVIEW_LIMIT: u64 = 8 * 1024 * 1024;
/// 音频 / 视频超过该大小时，选中只显示播放器，点击播放才下载到本地缓存。
const LAZY_MEDIA_THRESHOLD: u64 = 50 * 1024 * 1024;

/// 当前浏览的 S3 位置快照。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Location {
    mode: Mode,
    endpoint: String,
    bucket: String,
    /// 远程模式下对象键的真实前缀（以 `/` 结尾或为空）；内嵌模式恒为空。
    prefix_root: String,
}

impl Default for Location {
    fn default() -> Self {
        let config = S3Config::default();
        Self {
            mode: Mode::Embedded,
            endpoint: String::new(),
            bucket: config.bucket,
            prefix_root: String::new(),
        }
    }
}

impl Location {
    fn from_manager(manager: Option<&StorageManager>) -> Self {
        let Some(manager) = manager else {
            return Self::default();
        };
        let status = manager.status();
        let config = manager.config();
        let prefix_root = if status.mode == Mode::Remote {
            config.prefix_root()
        } else {
            String::new()
        };
        let endpoint = match status.mode {
            Mode::Embedded => status.embedded_endpoint.unwrap_or_default(),
            Mode::Remote => status.remote_endpoint.unwrap_or_default(),
        };
        Self {
            mode: status.mode,
            endpoint,
            bucket: status.bucket,
            prefix_root,
        }
    }

    fn mode_label(&self) -> &'static str {
        match self.mode {
            Mode::Embedded => "内嵌 S3",
            Mode::Remote => "远程 S3",
        }
    }

    fn full_key(&self, relative_key: &str) -> String {
        format!("{}{}", self.prefix_root, relative_key)
    }
}

/// 列表里的一行：目录或对象。
#[derive(Clone, Debug, PartialEq, Eq)]
struct S3ListEntry {
    /// 显示名称：目录名、文件名，或搜索时的完整对象键。
    label: String,
    /// 相对对象键；目录以 `/` 结尾。
    key: String,
    is_dir: bool,
    size: u64,
    /// 目录下的对象数；文件固定为 1。
    count: usize,
}

/// 列表为空时的提示种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EmptyHint {
    Bucket,
    Folder,
    Search,
}

/// 左侧对象列表的 delegate。
struct S3ListDelegate {
    entries: Vec<S3ListEntry>,
    selected: Option<String>,
    empty: EmptyHint,
}

impl Default for S3ListDelegate {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            selected: None,
            empty: EmptyHint::Bucket,
        }
    }
}

impl S3ListDelegate {
    fn replace(&mut self, entries: Vec<S3ListEntry>, empty: EmptyHint) {
        self.entries = entries;
        self.empty = empty;
    }

    fn entry_at(&self, row: usize) -> Option<&S3ListEntry> {
        self.entries.get(row)
    }

    fn selected_key(&self) -> Option<&str> {
        self.selected.as_deref()
    }
}

impl ListDelegate for S3ListDelegate {
    type Item = ListItem;

    fn items_count(&self, _section: usize, _cx: &App) -> usize {
        self.entries.len()
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let entry = self.entries.get(ix.row)?.clone();
        let selected = self.selected.as_deref() == Some(entry.key.as_str());
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let icon = if entry.is_dir {
            IconName::Folder
        } else {
            file_icon(&entry.key)
        };
        let meta = if entry.is_dir {
            format!("{} 项 · {}", entry.count, format_bytes(entry.size))
        } else {
            format_bytes(entry.size)
        };

        Some(
            ListItem::new(format!("s3-list-item:{}", entry.key))
                .selected(selected)
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap_2()
                        .items_center()
                        .child(Icon::new(icon).size_4().flex_shrink_0().text_color(muted))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_sm()
                                .child(entry.label.clone()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(muted)
                                .child(meta),
                        ),
                ),
        )
    }

    fn item_accessibility_label(&self, ix: IndexPath, _cx: &App) -> Option<SharedString> {
        self.entries.get(ix.row).map(|entry| {
            if entry.is_dir {
                SharedString::from(format!("{} 文件夹", entry.label))
            } else {
                SharedString::from(entry.label.clone())
            }
        })
    }

    fn set_selected_index(
        &mut self,
        ix: Option<IndexPath>,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) {
        self.selected = ix
            .and_then(|ix| self.entries.get(ix.row))
            .map(|entry| entry.key.clone());
        cx.notify();
    }

    fn render_empty(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let (icon, title, hint) = match self.empty {
            EmptyHint::Bucket => (
                IconName::Cloud,
                "这里还没有对象",
                "在最小行动或 GitHub 页添加数据后，会同步出现在这里",
            ),
            EmptyHint::Folder => (
                IconName::FolderOpen,
                "这个目录是空的",
                "点上方路径返回上一级，或到其他目录看看",
            ),
            EmptyHint::Search => (IconName::Search, "没有匹配的对象", "换个关键词再试一次"),
        };

        v_flex()
            .id("s3-list-empty")
            .test_support()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .p_4()
            .child(Icon::new(icon).size_8().text_color(muted))
            .child(div().text_sm().child(title))
            .child(div().text_xs().text_color(muted).text_center().child(hint))
            .into_any_element()
    }
}

/// 预览内容。
enum PreviewContent {
    Text {
        text: String,
        truncated: bool,
    },
    Image {
        image: Arc<Image>,
    },
    Media {
        path: PathBuf,
        label: String,
        kind: MediaKind,
        /// 大文件尚未下载时的按需下载状态；普通文件与已缓存文件为 `None`。
        lazy: Option<LazyMedia>,
    },
    Binary {
        dump: String,
        truncated: bool,
    },
    Notice(String),
}

/// 大音频 / 视频的按需下载状态。
#[derive(Clone, Debug)]
struct LazyMedia {
    /// 对象字节数，用于提示下载大小。
    size: u64,
    /// 是否正在下载；下载中重复点击播放不再触发新任务。
    downloading: bool,
    /// 上次下载失败的原因；再次点击播放会重试。
    error: Option<String>,
}

/// 当前选中对象的预览状态。
enum PreviewState {
    None,
    Loading {
        key: String,
        message: String,
    },
    Ready {
        key: String,
        content: PreviewContent,
    },
    Failed {
        key: String,
        error: String,
    },
}

/// 选中对象后如何取预览。
#[derive(Clone, Debug, PartialEq, Eq)]
enum PreviewPlan {
    Empty,
    Notice(String),
    Fetch { limit: usize, kind: PreviewKind },
    Media { kind: MediaKind },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PreviewKind {
    Image,
    Text,
    Binary,
}

pub struct S3BrowserView {
    manager: Option<Arc<StorageManager>>,
    search: Entity<InputState>,
    list: Entity<ListState<S3ListDelegate>>,
    split: Entity<ResizableState>,
    media_preview: Entity<MediaPreview>,
    /// 远程媒体预览下载到本机的临时缓存目录。
    preview_cache: PathBuf,
    /// 超过该大小的音频 / 视频延迟到点击播放时才下载。
    lazy_media_threshold: u64,
    location: Location,
    /// 最近一次成功列举的全部对象（键已去掉配置前缀）。
    objects: Vec<ObjectInfo>,
    /// 当前目录前缀（`""` 或 `"github/"` 形式）。
    prefix: String,
    /// 当前选中的相对对象键或目录前缀。
    selected: Option<String>,
    preview: PreviewState,
    loading: bool,
    loaded: bool,
    error: Option<String>,
    downloading: bool,
    list_revision: u64,
    preview_revision: u64,
    _subscriptions: Vec<Subscription>,
}

impl S3BrowserView {
    pub fn new(
        manager: Option<Arc<StorageManager>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new_with_cache(manager, default_preview_cache_dir(), window, cx)
    }

    fn new_with_cache(
        manager: Option<Arc<StorageManager>>,
        preview_cache: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new_with_options(manager, preview_cache, LAZY_MEDIA_THRESHOLD, window, cx)
    }

    fn new_with_options(
        manager: Option<Arc<StorageManager>>,
        preview_cache: PathBuf,
        lazy_media_threshold: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("搜索对象键…"));
        let list =
            cx.new(|cx| ListState::new(S3ListDelegate::default(), window, cx).searchable(false));
        let split = cx.new(|_| ResizableState::default());
        let media_preview = cx.new(MediaPreview::new);

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.observe_global::<gpui_kit::base::Theme>(|_, cx| cx.notify()));
        subscriptions.push(cx.observe(&media_preview, |_, _, cx| cx.notify()));
        subscriptions.push(
            cx.subscribe_in(&search, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.rebuild_entries(window, cx);
                }
            }),
        );
        subscriptions.push(cx.observe(&list, |this, list, cx| {
            let selection = list.read(cx).delegate().selected_key().map(str::to_string);
            if this.selected != selection {
                this.apply_selection(selection, cx);
            }
        }));
        subscriptions.push(cx.subscribe_in(
            &list,
            window,
            |this, _, event: &ListEvent, window, cx| match event {
                ListEvent::Confirm(ix) => this.confirm_entry(*ix, window, cx),
                ListEvent::Cancel => {
                    this.selected = None;
                    this.clear_preview(cx);
                    cx.notify();
                }
                ListEvent::Select(_) => {}
            },
        ));

        let mut view = Self {
            manager,
            search,
            list,
            split,
            media_preview,
            preview_cache,
            lazy_media_threshold,
            location: Location::default(),
            objects: Vec::new(),
            prefix: String::new(),
            selected: None,
            preview: PreviewState::None,
            loading: false,
            loaded: false,
            error: None,
            downloading: false,
            list_revision: 0,
            preview_revision: 0,
            _subscriptions: subscriptions,
        };
        view.reload(window, cx);
        view
    }

    /// 每次切到本页时调用：重新读取位置与对象列表。
    pub fn refresh_on_show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reload(window, cx);
    }

    /// 测试用：累计触发过多少次重新加载。
    #[cfg(test)]
    pub fn reload_revision(&self) -> u64 {
        self.list_revision
    }

    fn current_manager(&self) -> Option<Arc<StorageManager>> {
        self.manager.clone().or_else(crate::s3::manager)
    }

    /// 清空预览并停掉正在播放的媒体。
    fn clear_preview(&mut self, cx: &mut Context<Self>) {
        self.preview = PreviewState::None;
        self.preview_revision = self.preview_revision.wrapping_add(1);
        self.media_preview
            .update(cx, |preview, cx| preview.stop(cx));
    }

    /// 重新读取 S3 位置与对象列表。
    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let manager = self.current_manager();
        let location = Location::from_manager(manager.as_deref());
        if location != self.location {
            self.location = location;
            self.prefix.clear();
            self.selected = None;
            self.clear_preview(cx);
            self.objects.clear();
            self.loaded = false;
            self.rebuild_entries(window, cx);
        }

        self.list_revision = self.list_revision.wrapping_add(1);
        let revision = self.list_revision;
        self.loading = true;
        self.error = None;
        cx.notify();

        let Some(manager) = manager else {
            self.loading = false;
            self.loaded = true;
            self.error = Some("S3 存储尚未初始化".to_string());
            cx.notify();
            return;
        };

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { manager.list_objects("") })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.list_revision != revision {
                    return;
                }
                this.loading = false;
                this.loaded = true;
                match result {
                    Ok(objects) => {
                        let selected_changed = this.selected.as_deref().is_some_and(|key| {
                            let before = this
                                .objects
                                .iter()
                                .find(|object| object.key == key)
                                .map(|object| (object.size, object.etag.clone()));
                            let after = objects
                                .iter()
                                .find(|object| object.key == key)
                                .map(|object| (object.size, object.etag.clone()));
                            before != after
                        });
                        this.objects = objects;
                        this.error = None;
                        if !this.prefix.is_empty()
                            && !this
                                .objects
                                .iter()
                                .any(|object| object.key.starts_with(&this.prefix))
                        {
                            this.prefix.clear();
                        }
                        this.rebuild_entries(window, cx);
                        if selected_changed && let Some(key) = this.selected.clone() {
                            this.clear_preview(cx);
                            this.ensure_preview(key, cx);
                        }
                    }
                    Err(error) => {
                        this.error = Some(error.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 根据当前目录与搜索词重建左侧列表。
    fn rebuild_entries(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value().trim().to_string();
        let entries = if query.is_empty() {
            directory_entries(&self.objects, &self.prefix)
        } else {
            search_entries(&self.objects, &query)
        };
        let empty = if !query.is_empty() {
            EmptyHint::Search
        } else if self.prefix.is_empty() {
            EmptyHint::Bucket
        } else {
            EmptyHint::Folder
        };
        self.replace_entries(entries, empty, window, cx);
    }

    fn replace_entries(
        &mut self,
        entries: Vec<S3ListEntry>,
        empty: EmptyHint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selected_pos = self.selected.as_deref().and_then(|key| {
            entries
                .iter()
                .position(|entry| !entry.is_dir && entry.key == key)
        });
        if selected_pos.is_none() && self.selected.is_some() {
            self.selected = None;
            self.clear_preview(cx);
        }
        self.list.update(cx, |state, cx| {
            state.delegate_mut().replace(entries, empty);
            state.set_selected_index(selected_pos.map(IndexPath::new), window, cx);
            cx.notify();
        });
    }

    fn apply_selection(&mut self, selection: Option<String>, cx: &mut Context<Self>) {
        self.selected = selection;
        let Some(key) = self.selected.clone() else {
            self.clear_preview(cx);
            cx.notify();
            return;
        };
        if key.ends_with('/') {
            self.clear_preview(cx);
            cx.notify();
            return;
        }
        self.ensure_preview(key, cx);
        cx.notify();
    }

    fn confirm_entry(&mut self, ix: IndexPath, window: &mut Window, cx: &mut Context<Self>) {
        let entry = self.list.read(cx).delegate().entry_at(ix.row).cloned();
        let Some(entry) = entry else {
            return;
        };
        if entry.is_dir {
            self.enter_folder(entry.key, window, cx);
        } else {
            self.selected = Some(entry.key.clone());
            self.ensure_preview(entry.key, cx);
            cx.notify();
        }
    }

    fn enter_folder(&mut self, prefix: String, window: &mut Window, cx: &mut Context<Self>) {
        self.prefix = prefix;
        self.selected = None;
        self.clear_preview(cx);
        if !self.search.read(cx).value().trim().is_empty() {
            self.search
                .update(cx, |state, cx| state.set_value("", window, cx));
        }
        self.rebuild_entries(window, cx);
        cx.notify();
    }

    fn ensure_preview(&mut self, key: String, cx: &mut Context<Self>) {
        if let PreviewState::Loading { key: current, .. }
        | PreviewState::Ready { key: current, .. }
        | PreviewState::Failed { key: current, .. } = &self.preview
            && current == &key
        {
            return;
        }
        self.media_preview
            .update(cx, |preview, cx| preview.stop(cx));

        let Some(object) = self
            .objects
            .iter()
            .find(|object| object.key == key)
            .cloned()
        else {
            self.preview = PreviewState::None;
            self.preview_revision = self.preview_revision.wrapping_add(1);
            return;
        };
        let plan = preview_plan(&key, object.size);
        self.preview_revision = self.preview_revision.wrapping_add(1);
        let revision = self.preview_revision;

        match plan {
            PreviewPlan::Empty => {
                self.preview = PreviewState::Ready {
                    key,
                    content: PreviewContent::Notice("空对象（0 字节）".to_string()),
                };
            }
            PreviewPlan::Notice(message) => {
                self.preview = PreviewState::Ready {
                    key,
                    content: PreviewContent::Notice(message),
                };
            }
            PreviewPlan::Media { kind } => {
                let Some(manager) = self.current_manager() else {
                    self.preview = PreviewState::Failed {
                        key,
                        error: "S3 存储尚未初始化".to_string(),
                    };
                    return;
                };
                let label = file_name(&key).to_string();
                // 内嵌模式下对象就是本机文件，直接交给播放器，避免复制大文件。
                if let Some(path) = manager.embedded_object_path(&key) {
                    self.preview = PreviewState::Ready {
                        key,
                        content: PreviewContent::Media {
                            path,
                            label,
                            kind,
                            lazy: None,
                        },
                    };
                    return;
                }
                // 远程附件通常已由同步线程缓存到本机；ETag 一致时直接播放缓存。
                if let Some(path) = manager.cached_media_path(&key, &object.etag) {
                    self.preview = PreviewState::Ready {
                        key,
                        content: PreviewContent::Media {
                            path,
                            label,
                            kind,
                            lazy: None,
                        },
                    };
                    return;
                }
                let cache_path = preview_cache_path(&self.preview_cache, &self.location, &object);
                if cache_path.is_file() {
                    self.preview = PreviewState::Ready {
                        key,
                        content: PreviewContent::Media {
                            path: cache_path,
                            label,
                            kind,
                            lazy: None,
                        },
                    };
                    return;
                }
                // 大音频 / 视频不随选中立即下载：先显示播放器卡片，点击播放时再拉取。
                if object.size > self.lazy_media_threshold {
                    self.preview = PreviewState::Ready {
                        key,
                        content: PreviewContent::Media {
                            path: cache_path,
                            label,
                            kind,
                            lazy: Some(LazyMedia {
                                size: object.size,
                                downloading: false,
                                error: None,
                            }),
                        },
                    };
                    return;
                }
                let message = format!("正在下载{}（{}）…", kind.label(), format_bytes(object.size));
                self.preview = PreviewState::Loading {
                    key: key.clone(),
                    message,
                };
                cx.spawn(async move |this, cx| {
                    let key_for_task = key.clone();
                    let path_for_task = cache_path.clone();
                    let result = cx
                        .background_spawn(async move {
                            manager
                                .download_object_to_file(&key_for_task, &path_for_task)
                                .map_err(|error| error.to_string())
                        })
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        if this.preview_revision != revision
                            || this.selected.as_deref() != Some(key.as_str())
                        {
                            return;
                        }
                        this.preview = match result {
                            Ok(true) => PreviewState::Ready {
                                key: key.clone(),
                                content: PreviewContent::Media {
                                    path: cache_path,
                                    label,
                                    kind,
                                    lazy: None,
                                },
                            },
                            Ok(false) => PreviewState::Failed {
                                key: key.clone(),
                                error: "对象不存在，可能已被删除".to_string(),
                            },
                            Err(error) => PreviewState::Failed {
                                key: key.clone(),
                                error,
                            },
                        };
                        cx.notify();
                    });
                })
                .detach();
            }
            PreviewPlan::Fetch { limit, kind } => {
                let Some(manager) = self.current_manager() else {
                    self.preview = PreviewState::Failed {
                        key,
                        error: "S3 存储尚未初始化".to_string(),
                    };
                    return;
                };
                self.preview = PreviewState::Loading {
                    key: key.clone(),
                    message: "正在读取预览…".to_string(),
                };
                let total_size = object.size;
                cx.spawn(async move |this, cx| {
                    let key_for_task = key.clone();
                    let result = cx
                        .background_spawn(async move {
                            manager
                                .get_object_prefix(&key_for_task, limit)
                                .map_err(|error| error.to_string())
                        })
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        if this.preview_revision != revision
                            || this.selected.as_deref() != Some(key.as_str())
                        {
                            return;
                        }
                        this.preview = match result {
                            Ok(Some(bytes)) => PreviewState::Ready {
                                key: key.clone(),
                                content: build_preview_content(&key, bytes, total_size, kind),
                            },
                            Ok(None) => PreviewState::Failed {
                                key: key.clone(),
                                error: "对象不存在，可能已被删除".to_string(),
                            },
                            Err(error) => PreviewState::Failed {
                                key: key.clone(),
                                error,
                            },
                        };
                        cx.notify();
                    });
                })
                .detach();
            }
        }
    }

    /// 点击播放时调用：大文件尚未下载则先下载到本地缓存，完成后自动播放。
    fn request_lazy_media_play(
        &mut self,
        key: &str,
        path: &Path,
        kind: MediaKind,
        cx: &mut Context<Self>,
    ) {
        let downloading = match &self.preview {
            PreviewState::Ready {
                key: current,
                content:
                    PreviewContent::Media {
                        path: current_path,
                        lazy,
                        ..
                    },
            } if current == key && current_path == path => {
                let Some(lazy) = lazy else {
                    // 已经就绪：直接播放（已打开的独立窗口可能仍持有旧的拦截回调）。
                    let path = current_path.clone();
                    self.media_preview
                        .update(cx, |preview, cx| preview.play(&path, kind, cx));
                    return;
                };
                lazy.downloading
            }
            _ => return,
        };
        if downloading {
            return;
        }
        if path.is_file() {
            self.finish_lazy_media(key, path, kind, cx);
            return;
        }
        let Some(manager) = self.current_manager() else {
            self.set_lazy_media_error(key, "S3 存储尚未初始化");
            cx.notify();
            return;
        };
        if let PreviewState::Ready {
            content: PreviewContent::Media {
                lazy: Some(lazy), ..
            },
            ..
        } = &mut self.preview
        {
            lazy.downloading = true;
            lazy.error = None;
        }
        cx.notify();

        let revision = self.preview_revision;
        let key = key.to_string();
        let cache_path = path.to_path_buf();
        cx.spawn(async move |this, cx| {
            let key_for_task = key.clone();
            let path_for_task = cache_path.clone();
            let result = cx
                .background_spawn(async move {
                    manager
                        .download_object_to_file(&key_for_task, &path_for_task)
                        .map_err(|error| error.to_string())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.preview_revision != revision
                    || this.selected.as_deref() != Some(key.as_str())
                {
                    return;
                }
                match result {
                    Ok(true) => this.finish_lazy_media(&key, &cache_path, kind, cx),
                    Ok(false) => {
                        this.set_lazy_media_error(&key, "对象不存在，可能已被删除");
                    }
                    Err(error) => this.set_lazy_media_error(&key, &error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 下载完成（或本地文件已存在）后清掉按需下载状态并开始播放。
    fn finish_lazy_media(
        &mut self,
        key: &str,
        path: &Path,
        kind: MediaKind,
        cx: &mut Context<Self>,
    ) {
        if let PreviewState::Ready {
            key: current,
            content: PreviewContent::Media { lazy, .. },
        } = &mut self.preview
            && current.as_str() == key
        {
            *lazy = None;
        }
        self.media_preview
            .update(cx, |preview, cx| preview.play(path, kind, cx));
        cx.notify();
    }

    /// 记录按需下载失败，允许用户再次点击播放重试。
    fn set_lazy_media_error(&mut self, key: &str, error: &str) {
        if let PreviewState::Ready {
            key: current,
            content: PreviewContent::Media {
                lazy: Some(lazy), ..
            },
        } = &mut self.preview
            && current.as_str() == key
        {
            lazy.downloading = false;
            lazy.error = Some(error.to_string());
        }
    }

    fn selected_object(&self) -> Option<ObjectInfo> {
        let key = self.selected.as_deref()?;
        self.objects
            .iter()
            .find(|object| object.key == key)
            .cloned()
    }

    /// 下载当前选中的对象到本地文件。
    fn download_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.downloading {
            return;
        }
        let Some(object) = self.selected_object() else {
            return;
        };
        let Some(manager) = self.current_manager() else {
            window.push_notification(Notification::error("S3 存储尚未初始化"), cx);
            return;
        };
        let key = object.key.clone();
        let suggested = file_name(&key).to_string();
        let directory = default_download_dir();
        let receiver = cx.prompt_for_new_path(&directory, Some(&suggested));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = receiver.await else {
                return;
            };
            let _ = this.update_in(cx, |this, _, cx| {
                this.downloading = true;
                cx.notify();
            });
            let key_for_task = key.clone();
            let path_for_task = path.clone();
            let result = cx
                .background_spawn(async move {
                    match manager.get_object(&key_for_task) {
                        Ok(Some(bytes)) => std::fs::write(&path_for_task, &bytes)
                            .map(|()| bytes.len())
                            .map_err(|error| format!("写入文件失败：{error}")),
                        Ok(None) => Err("对象不存在，可能已被删除".to_string()),
                        Err(error) => Err(error.to_string()),
                    }
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.downloading = false;
                match result {
                    Ok(bytes) => window.push_notification(
                        Notification::success(format!(
                            "已保存 {}（{}）到 {}",
                            suggested,
                            format_bytes(bytes as u64),
                            path.display()
                        )),
                        cx,
                    ),
                    Err(error) => window.push_notification(Notification::error(error), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_header(&self, muted: Hsla, border: Hsla, cx: &mut Context<Self>) -> impl IntoElement {
        let total_size: u64 = self.objects.iter().map(|object| object.size).sum();
        let count_text = format!(
            "{} 个对象 · {}",
            self.objects.len(),
            format_bytes(total_size)
        );
        let location_text = if self.location.endpoint.is_empty() {
            format!("Bucket {} · 前缀 /", self.location.bucket)
        } else if self.location.prefix_root.is_empty() {
            format!(
                "{} · Bucket {}",
                self.location.endpoint, self.location.bucket
            )
        } else {
            format!(
                "{} · Bucket {} · 前缀 {}",
                self.location.endpoint, self.location.bucket, self.location.prefix_root
            )
        };

        h_flex()
            .items_start()
            .gap_3()
            .px_6()
            .py_4()
            .border_b_1()
            .border_color(border)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(Icon::new(IconName::Cloud).size_4().text_color(muted))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("S3 对象"),
                            )
                            .child(Tag::secondary().small().child(self.location.mode_label()))
                            .child(div().text_xs().text_color(muted).child(count_text)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(copyable(location_text)),
                    ),
            )
            .child(
                Button::new("s3-refresh")
                    .icon(IconName::RefreshCw)
                    .label("刷新")
                    .outline()
                    .loading(self.loading)
                    .disabled(self.loading)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.reload(window, cx);
                    })),
            )
    }

    fn render_list_panel(
        &self,
        muted: Hsla,
        border: Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let query = self.search.read(cx).value().trim().to_string();
        let breadcrumb = breadcrumb(&self.prefix, &self.location.bucket);
        let breadcrumb_count = breadcrumb.len();
        let crumbs: Vec<AnyElement> = breadcrumb
            .into_iter()
            .enumerate()
            .map(|(index, (label, prefix))| {
                let is_current = index + 1 == breadcrumb_count;
                let mut element = h_flex().items_center().gap_1().min_w_0().max_w_full().when(
                    index > 0,
                    |this| {
                        this.child(
                            Icon::new(IconName::ChevronRight)
                                .size_3()
                                .flex_shrink_0()
                                .text_color(muted),
                        )
                    },
                );
                if is_current {
                    element = element.child(
                        div()
                            .id("s3-crumb-current")
                            .test_support()
                            .min_w_0()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(label),
                    );
                } else {
                    element = element.child(
                        // Button 自身 `flex_shrink_0`，包一层可收缩的裁剪容器，
                        // 单个路径段比面板还宽时也不会顶出面板。
                        div().min_w_0().overflow_hidden().child(
                            Button::new(format!("s3-crumb:{prefix}"))
                                .ghost()
                                .small()
                                .label(label)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.enter_folder(prefix.clone(), window, cx);
                                })),
                        ),
                    );
                }
                element.into_any_element()
            })
            .collect();

        let folder_count = directory_entries(&self.objects, &self.prefix)
            .into_iter()
            .filter(|entry| entry.is_dir)
            .count();
        let file_count = self
            .objects
            .iter()
            .filter(|object| {
                object.key.starts_with(&self.prefix)
                    && !object.key[self.prefix.len()..].contains('/')
            })
            .count();
        let summary = if query.is_empty() {
            format!("{folder_count} 个文件夹 · {file_count} 个对象")
        } else {
            format!(
                "搜索「{query}」· {} 个结果",
                self.list.read(cx).delegate().entries.len()
            )
        };

        v_flex()
            .w_full()
            .h_full()
            .min_h_0()
            .flex_shrink_0()
            .border_r_1()
            .border_color(border)
            .child(
                v_flex()
                    .gap_2()
                    .p_3()
                    .border_b_1()
                    .border_color(border)
                    .child(
                        div().id("s3-search").test_support().child(
                            Input::new(&self.search)
                                .small()
                                .cleanable(true)
                                .prefix(Icon::new(IconName::Search).size_3p5().text_color(muted)),
                        ),
                    )
                    .child(
                        h_flex()
                            .id("s3-breadcrumb")
                            .test_support()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .gap_1()
                            .flex_wrap()
                            .overflow_hidden()
                            .children(crumbs),
                    )
                    .child(
                        h_flex().gap_2().items_center().justify_between().child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(muted)
                                .truncate()
                                .child(summary),
                        ),
                    )
                    .when_some(self.error.clone(), |this, error| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().warning)
                                .child(format!("读取失败：{error}")),
                        )
                    }),
            )
            .child(self.render_list_body(muted, cx))
    }

    fn render_list_body(&self, muted: Hsla, cx: &mut Context<Self>) -> AnyElement {
        if self.loading && self.objects.is_empty() && !self.loaded {
            return v_flex()
                .id("s3-loading")
                .test_support()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Spinner::new())
                .child(div().text_xs().text_color(muted).child("正在读取对象列表…"))
                .into_any_element();
        }
        if let Some(error) = self.error.clone()
            && self.objects.is_empty()
        {
            return v_flex()
                .id("s3-error")
                .test_support()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .p_4()
                .child(
                    Icon::new(IconName::CircleAlert)
                        .size_8()
                        .text_color(cx.theme().warning),
                )
                .child(div().text_sm().child("无法读取对象列表"))
                .child(div().text_xs().text_color(muted).text_center().child(error))
                .child(
                    Button::new("s3-retry")
                        .icon(IconName::RefreshCw)
                        .label("重试")
                        .outline()
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.reload(window, cx);
                        })),
                )
                .into_any_element();
        }
        div()
            .flex_1()
            .min_h_0()
            .child(List::new(&self.list))
            .into_any_element()
    }

    fn render_detail(
        &self,
        muted: Hsla,
        border: Hsla,
        radius: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(key) = self.selected.clone() else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_3()
                .child(Icon::new(IconName::Cloud).size_10().text_color(muted))
                .child(div().text_sm().child("从左侧选一个对象"))
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("可以查看元数据与内容预览，也可以下载到本地"),
                )
                .into_any_element();
        };

        if key.ends_with('/') {
            return v_flex()
                .id("s3-detail-scroll")
                .test_support()
                .size_full()
                .min_h_0()
                .overflow_y_scroll()
                .child(self.render_folder_detail(&key, muted, border, radius, cx))
                .into_any_element();
        }
        let Some(object) = self.selected_object() else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child("这个对象已经不在列表里了"),
                )
                .into_any_element();
        };
        v_flex()
            .id("s3-detail-scroll")
            .test_support()
            .size_full()
            .min_h_0()
            .overflow_y_scroll()
            .child(self.render_object_detail(&object, muted, border, radius, cx))
            .into_any_element()
    }

    fn render_folder_detail(
        &self,
        key: &str,
        muted: Hsla,
        border: Hsla,
        radius: Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = folder_name(key).to_string();
        let prefix = key.to_string();
        let (count, size) = folder_stats(&self.objects, key);
        let full_key = self.location.full_key(key);

        v_flex()
            .id("s3-object-detail")
            .test_support()
            .w_full()
            .min_w_0()
            .gap_4()
            .p_6()
            .child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(
                        Icon::new(IconName::FolderOpen)
                            .size_6()
                            .flex_shrink_0()
                            .text_color(muted),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(copyable_as("s3-folder-name", name)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(copyable_as("s3-folder-key", full_key)),
                            ),
                    )
                    .child(
                        Button::new("s3-open-folder")
                            .icon(IconName::FolderOpen)
                            .label("打开文件夹")
                            .outline()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.enter_folder(prefix.clone(), window, cx);
                            })),
                    ),
            )
            .child(
                v_flex()
                    .gap_2()
                    .p_3()
                    .rounded(radius)
                    .border_1()
                    .border_color(border)
                    .child(meta_row("对象数", format!("{count} 个"), muted))
                    .child(meta_row("总大小", format_bytes(size), muted)),
            )
            .into_any_element()
    }

    fn render_object_detail(
        &self,
        object: &ObjectInfo,
        muted: Hsla,
        border: Hsla,
        radius: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let full_key = self.location.full_key(&object.key);
        let name = file_name(&object.key).to_string();
        let theme = cx.theme();

        v_flex()
            .id("s3-object-detail")
            .test_support()
            .w_full()
            .min_w_0()
            .gap_4()
            .p_6()
            .child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(
                        Icon::new(file_icon(&object.key))
                            .size_6()
                            .flex_shrink_0()
                            .text_color(muted),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(copyable_as("s3-object-name", name)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(copyable_as("s3-object-key", full_key.clone())),
                            ),
                    )
                    .child(
                        Button::new("s3-copy-key")
                            .icon(IconName::Copy)
                            .ghost()
                            .small()
                            .tooltip("复制对象键")
                            .on_click({
                                let full_key = full_key.clone();
                                move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        full_key.clone(),
                                    ));
                                }
                            }),
                    ),
            )
            .child(
                h_flex().gap_2().child(
                    Button::new("s3-download")
                        .icon(IconName::Download)
                        .label("下载到本地…")
                        .outline()
                        .loading(self.downloading)
                        .disabled(self.downloading)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.download_selected(window, cx);
                        })),
                ),
            )
            .child(
                v_flex()
                    .gap_2()
                    .p_3()
                    .rounded(radius)
                    .border_1()
                    .border_color(border)
                    .child(meta_row("大小", format_bytes(object.size), muted))
                    .child(meta_row(
                        "修改时间",
                        format_modified(object.last_modified.as_deref()),
                        muted,
                    ))
                    .child(
                        h_flex()
                            .gap_3()
                            .items_start()
                            .child(
                                div()
                                    .w_20()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .text_color(muted)
                                    .child("ETag"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .font_family(theme.mono_font_family.clone())
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(copyable_as(
                                        "s3-object-etag",
                                        if object.etag.is_empty() {
                                            "未知".to_string()
                                        } else {
                                            object.etag.clone()
                                        },
                                    )),
                            ),
                    )
                    .child(meta_row(
                        "存储位置",
                        format!("{} · {}", self.location.mode_label(), self.location.bucket),
                        muted,
                    )),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex().items_center().gap_2().child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(muted)
                                .child("预览"),
                        ),
                    )
                    .child(self.render_preview(object, muted, border, radius, cx)),
            )
    }

    fn render_preview(
        &self,
        object: &ObjectInfo,
        muted: Hsla,
        border: Hsla,
        radius: Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let surface = theme.muted;
        let foreground = theme.foreground;
        let mono = theme.mono_font_family.clone();
        let key = object.key.as_str();
        let state_matches = match &self.preview {
            PreviewState::Loading { key: current, .. }
            | PreviewState::Ready { key: current, .. }
            | PreviewState::Failed { key: current, .. } => current == key,
            PreviewState::None => false,
        };

        if !state_matches {
            return v_flex()
                .id("s3-preview")
                .test_support()
                .gap_2()
                .p_3()
                .rounded(radius)
                .border_1()
                .border_color(border)
                .bg(surface)
                .child(div().text_xs().text_color(muted).child("正在读取预览…"))
                .into_any_element();
        }

        match &self.preview {
            PreviewState::None => v_flex()
                .id("s3-preview")
                .test_support()
                .p_3()
                .rounded(radius)
                .border_1()
                .border_color(border)
                .bg(surface)
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("选择对象后显示预览"),
                )
                .into_any_element(),
            PreviewState::Loading { message, .. } => v_flex()
                .id("s3-preview")
                .test_support()
                .items_center()
                .justify_center()
                .gap_2()
                .p_6()
                .rounded(radius)
                .border_1()
                .border_color(border)
                .bg(surface)
                .child(Spinner::new())
                .child(div().text_xs().text_color(muted).child(message.clone()))
                .into_any_element(),
            PreviewState::Failed { error, .. } => v_flex()
                .id("s3-preview")
                .test_support()
                .gap_2()
                .p_3()
                .rounded(radius)
                .border_1()
                .border_color(border)
                .bg(surface)
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.warning)
                        .child(format!("无法读取预览：{error}")),
                )
                .into_any_element(),
            PreviewState::Ready {
                key: preview_key,
                content,
            } => match content {
                PreviewContent::Text { text, truncated } => v_flex()
                    .id("s3-preview")
                    .test_support()
                    .gap_2()
                    .child(
                        v_flex()
                            .id("s3-preview-text")
                            .test_support()
                            .p_3()
                            .rounded(radius)
                            .border_1()
                            .border_color(border)
                            .bg(surface)
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .font_family(mono)
                                    .text_xs()
                                    .text_color(foreground)
                                    .child(text.clone()),
                            ),
                    )
                    .when(*truncated, |this| {
                        this.child(div().text_xs().text_color(muted).child(format!(
                            "仅显示前 {}，完整内容请下载到本地查看",
                            format_bytes(text.len() as u64)
                        )))
                    })
                    .into_any_element(),
                PreviewContent::Binary { dump, truncated } => v_flex()
                    .id("s3-preview")
                    .test_support()
                    .gap_2()
                    .child(
                        v_flex()
                            .id("s3-preview-binary")
                            .test_support()
                            .p_3()
                            .rounded(radius)
                            .border_1()
                            .border_color(border)
                            .bg(surface)
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .font_family(mono)
                                    .text_xs()
                                    .text_color(foreground)
                                    .child(dump.clone()),
                            ),
                    )
                    .when(*truncated, |this| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child("二进制对象，仅显示开头一段十六进制内容"),
                        )
                    })
                    .into_any_element(),
                PreviewContent::Image { image } => v_flex()
                    .id("s3-preview")
                    .test_support()
                    .p_3()
                    .rounded(radius)
                    .border_1()
                    .border_color(border)
                    .bg(surface)
                    .child(
                        img(image.clone())
                            .id("s3-preview-image")
                            .w_full()
                            .max_h(rems(24.))
                            .object_fit(ObjectFit::Contain),
                    )
                    .into_any_element(),
                PreviewContent::Media {
                    path,
                    label,
                    kind,
                    lazy,
                } => {
                    let gate: Option<PlayGate> = lazy.as_ref().map(|_| {
                        let weak = cx.weak_entity();
                        let key = preview_key.clone();
                        let path = path.clone();
                        let kind = *kind;
                        Rc::new(
                            move |_path: &Path,
                                  _kind: MediaKind,
                                  _window: &mut Window,
                                  cx: &mut App| {
                                let _ = weak.update(cx, |this, cx| {
                                    this.request_lazy_media_play(&key, &path, kind, cx);
                                });
                            },
                        ) as PlayGate
                    });
                    let card = match kind {
                        MediaKind::Audio => self
                            .media_preview
                            .read(cx)
                            .audio_card_with_gate(path, label, 0, gate, cx),
                        MediaKind::Video => self
                            .media_preview
                            .read(cx)
                            .video_card_with_gate(path, label, 0, gate, cx),
                        MediaKind::Image => unreachable!("图片不走媒体播放器"),
                    };
                    let mut container = v_flex()
                        .id("s3-preview")
                        .test_support()
                        .gap_2()
                        .p_3()
                        .rounded(radius)
                        .border_1()
                        .border_color(border)
                        .bg(surface)
                        .child(card);
                    if let Some(lazy) = lazy {
                        container =
                            container.child(lazy_media_hint(*kind, lazy, muted, theme.warning));
                    }
                    container.into_any_element()
                }
                PreviewContent::Notice(message) => v_flex()
                    .id("s3-preview")
                    .test_support()
                    .gap_2()
                    .p_3()
                    .rounded(radius)
                    .border_1()
                    .border_color(border)
                    .bg(surface)
                    .child(
                        div()
                            .id("s3-preview-notice")
                            .test_support()
                            .text_xs()
                            .text_color(muted)
                            .child(message.clone()),
                    )
                    .into_any_element(),
            },
        }
    }
}

impl Render for S3BrowserView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let background = theme.background;
        let foreground = theme.foreground;
        let muted = theme.muted_foreground;
        let border = theme.border;
        let radius = theme.radius;

        let header = self.render_header(muted, border, cx).into_any_element();
        let list_panel = self.render_list_panel(muted, border, cx).into_any_element();
        let detail = self
            .render_detail(muted, border, radius, cx)
            .into_any_element();

        v_flex()
            .id("s3-browser-root")
            .test_support()
            .size_full()
            .min_w_0()
            .bg(background)
            .text_color(foreground)
            .child(header)
            .child(
                h_flex().flex_1().min_h_0().min_w_0().items_stretch().child(
                    h_resizable("s3-browser-split")
                        .with_state(&self.split)
                        .child(
                            resizable_panel()
                                .size(px(LIST_WIDTH))
                                .size_range(px(LIST_MIN_WIDTH)..px(LIST_MAX_WIDTH))
                                .flex_none()
                                .child(
                                    div()
                                        .id("s3-list-column")
                                        .test_support()
                                        .size_full()
                                        .child(list_panel),
                                ),
                        )
                        .child(
                            resizable_panel()
                                .child(div().flex_1().min_w_0().h_full().min_h_0().child(detail)),
                        ),
                ),
            )
    }
}

fn meta_row(label: &'static str, value: String, muted: Hsla) -> impl IntoElement {
    h_flex()
        .gap_3()
        .items_start()
        .child(
            div()
                .w_20()
                .flex_shrink_0()
                .text_xs()
                .text_color(muted)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_sm()
                .child(copyable_as(format!("s3-meta:{label}"), value)),
        )
}

/// 把当前目录下的对象归并成「文件夹 + 文件」的列表。
fn directory_entries(objects: &[ObjectInfo], prefix: &str) -> Vec<S3ListEntry> {
    let mut folders: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    let mut files = Vec::new();
    for object in objects {
        let Some(rest) = object.key.strip_prefix(prefix) else {
            continue;
        };
        if rest.is_empty() {
            continue;
        }
        if let Some(index) = rest.find('/') {
            let name = &rest[..index];
            if name.is_empty() {
                continue;
            }
            let entry = folders.entry(name.to_string()).or_default();
            entry.0 += 1;
            entry.1 += object.size;
        } else {
            files.push(S3ListEntry {
                label: rest.to_string(),
                key: object.key.clone(),
                is_dir: false,
                size: object.size,
                count: 1,
            });
        }
    }
    let mut entries: Vec<S3ListEntry> = folders
        .into_iter()
        .map(|(name, (count, size))| S3ListEntry {
            label: name.clone(),
            key: format!("{prefix}{name}/"),
            is_dir: true,
            size,
            count,
        })
        .collect();
    entries.sort_by(|left, right| {
        left.label
            .to_lowercase()
            .cmp(&right.label.to_lowercase())
            .then_with(|| left.label.cmp(&right.label))
    });
    files.sort_by(|left, right| {
        left.label
            .to_lowercase()
            .cmp(&right.label.to_lowercase())
            .then_with(|| left.label.cmp(&right.label))
    });
    entries.extend(files);
    entries
}

/// 按关键词过滤全部对象（忽略大小写），返回扁平的结果列表。
fn search_entries(objects: &[ObjectInfo], query: &str) -> Vec<S3ListEntry> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut entries: Vec<S3ListEntry> = objects
        .iter()
        .filter(|object| object.key.to_lowercase().contains(&needle))
        .map(|object| S3ListEntry {
            label: object.key.clone(),
            key: object.key.clone(),
            is_dir: false,
            size: object.size,
            count: 1,
        })
        .collect();
    entries.sort_by(|left, right| {
        left.key
            .to_lowercase()
            .cmp(&right.key.to_lowercase())
            .then_with(|| left.key.cmp(&right.key))
    });
    entries
}

/// 面包屑：桶名 + 每一级目录，返回（显示名，进入后的前缀）。
fn breadcrumb(prefix: &str, bucket: &str) -> Vec<(String, String)> {
    let root = if bucket.trim().is_empty() {
        "Bucket".to_string()
    } else {
        bucket.to_string()
    };
    let mut result = vec![(root, String::new())];
    let mut accumulated = String::new();
    for segment in prefix
        .trim_matches('/')
        .split('/')
        .filter(|segment| !segment.is_empty())
    {
        accumulated.push_str(segment);
        accumulated.push('/');
        result.push((segment.to_string(), accumulated.clone()));
    }
    result
}

fn folder_name(prefix: &str) -> &str {
    prefix
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(prefix)
}

fn file_name(key: &str) -> &str {
    key.rsplit('/').next().unwrap_or(key)
}

fn folder_stats(objects: &[ObjectInfo], prefix: &str) -> (usize, u64) {
    objects
        .iter()
        .filter(|object| object.key.starts_with(prefix))
        .fold((0, 0), |(count, size), object| {
            (count + 1, size + object.size)
        })
}

fn format_modified(raw: Option<&str>) -> String {
    let Some(raw) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return "未知".to_string();
    };
    chrono::DateTime::parse_from_rfc3339(raw).map_or_else(
        |_| raw.to_string(),
        |time| {
            time.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        },
    )
}

fn file_icon(key: &str) -> IconName {
    if image_format_for_key(key).is_some() {
        IconName::FileImage
    } else if is_text_key(key) {
        IconName::FileText
    } else {
        IconName::File
    }
}

fn extension(key: &str) -> Option<String> {
    let name = file_name(key);
    let (_, ext) = name.rsplit_once('.')?;
    if ext.is_empty() {
        None
    } else {
        Some(ext.to_ascii_lowercase())
    }
}

fn image_format_for_key(key: &str) -> Option<ImageFormat> {
    match extension(key)?.as_str() {
        "png" => Some(ImageFormat::Png),
        "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
        "webp" => Some(ImageFormat::Webp),
        "gif" => Some(ImageFormat::Gif),
        "svg" => Some(ImageFormat::Svg),
        "bmp" => Some(ImageFormat::Bmp),
        "tif" | "tiff" => Some(ImageFormat::Tiff),
        "ico" => Some(ImageFormat::Ico),
        "pbm" | "pgm" | "ppm" | "pnm" => Some(ImageFormat::Pnm),
        _ => None,
    }
}

/// 根据对象键判断是否为音频 / 视频；图片与普通文件返回 `None`。
fn media_kind_for_key(key: &str) -> Option<MediaKind> {
    match MediaKind::from_path(Path::new(key)) {
        MediaKind::Audio => Some(MediaKind::Audio),
        MediaKind::Video => Some(MediaKind::Video),
        MediaKind::Image => None,
    }
}

fn is_text_key(key: &str) -> bool {
    matches!(
        extension(key).as_deref(),
        Some(
            "txt"
                | "md"
                | "markdown"
                | "json"
                | "jsonl"
                | "yaml"
                | "yml"
                | "toml"
                | "xml"
                | "html"
                | "htm"
                | "css"
                | "js"
                | "mjs"
                | "cjs"
                | "ts"
                | "tsx"
                | "jsx"
                | "rs"
                | "py"
                | "go"
                | "java"
                | "c"
                | "h"
                | "cpp"
                | "hpp"
                | "cs"
                | "sh"
                | "bat"
                | "cmd"
                | "ps1"
                | "sql"
                | "csv"
                | "tsv"
                | "log"
                | "ini"
                | "cfg"
                | "conf"
                | "env"
                | "lock"
                | "ics"
                | "vcf"
        )
    )
}

fn preview_plan(key: &str, size: u64) -> PreviewPlan {
    if size == 0 {
        return PreviewPlan::Empty;
    }
    if let Some(kind) = media_kind_for_key(key) {
        return PreviewPlan::Media { kind };
    }
    if image_format_for_key(key).is_some() {
        if size > IMAGE_PREVIEW_LIMIT {
            return PreviewPlan::Notice(format!(
                "图片较大（{}），请下载到本地查看。",
                format_bytes(size)
            ));
        }
        return PreviewPlan::Fetch {
            limit: size as usize,
            kind: PreviewKind::Image,
        };
    }
    let (limit, kind) = if is_text_key(key) {
        (
            size.min(TEXT_PREVIEW_LIMIT as u64) as usize,
            PreviewKind::Text,
        )
    } else {
        (
            size.min(BINARY_PREVIEW_LIMIT as u64) as usize,
            PreviewKind::Binary,
        )
    };
    PreviewPlan::Fetch { limit, kind }
}

fn build_preview_content(
    key: &str,
    bytes: Vec<u8>,
    total_size: u64,
    kind: PreviewKind,
) -> PreviewContent {
    if kind == PreviewKind::Image
        && let Some(format) = image_format_for_key(key)
        && looks_like_image(format, &bytes)
    {
        return PreviewContent::Image {
            image: Arc::new(Image::from_bytes(format, bytes)),
        };
    }
    let truncated = total_size > bytes.len() as u64;
    if let Some(text) = text_content(&bytes) {
        PreviewContent::Text {
            text: text.to_string(),
            truncated,
        }
    } else {
        PreviewContent::Binary {
            dump: hex_dump(&bytes),
            truncated,
        }
    }
}

fn text_content(bytes: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(bytes).ok()?;
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return None;
    }
    Some(text)
}

fn looks_like_image(format: ImageFormat, bytes: &[u8]) -> bool {
    match format {
        ImageFormat::Png => bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]),
        ImageFormat::Jpeg => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        ImageFormat::Gif => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        ImageFormat::Webp => {
            bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
        }
        ImageFormat::Bmp => bytes.starts_with(b"BM"),
        ImageFormat::Ico => bytes.starts_with(&[0, 0, 1, 0]),
        ImageFormat::Tiff => bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*"),
        ImageFormat::Svg => {
            let head = &bytes[..bytes.len().min(512)];
            String::from_utf8_lossy(head)
                .to_ascii_lowercase()
                .contains("<svg")
        }
        ImageFormat::Pnm => matches!(
            bytes.get(..2),
            Some(b"P1" | b"P2" | b"P3" | b"P4" | b"P5" | b"P6")
        ),
    }
}

fn hex_dump(bytes: &[u8]) -> String {
    let mut output = String::new();
    for (line, chunk) in bytes.chunks(16).enumerate() {
        output.push_str(&format!("{:08x}  ", line * 16));
        for index in 0..16 {
            match chunk.get(index) {
                Some(byte) => output.push_str(&format!("{byte:02x} ")),
                None => output.push_str("   "),
            }
            if index == 7 {
                output.push(' ');
            }
        }
        output.push(' ');
        for &byte in chunk {
            output.push(if (0x20..=0x7e).contains(&byte) {
                char::from(byte)
            } else {
                '.'
            });
        }
        output.push('\n');
    }
    output
}

/// 下载时默认打开用户下载目录；取不到就退回主目录或临时目录。
fn default_download_dir() -> PathBuf {
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let home = PathBuf::from(profile);
        let downloads = home.join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
        if home.is_dir() {
            return home;
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        let downloads = home.join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
        if home.is_dir() {
            return home;
        }
    }
    std::env::temp_dir()
}

/// 每个 S3 浏览页独享一个临时缓存目录，避免与其它实例或测试互相清理。
fn default_preview_cache_dir() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "ngy-ai-workspace-s3-preview-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

/// 预览缓存文件路径：按存储位置、对象键、ETag、大小与修改时间生成稳定文件名，
/// 切换存储位置或对象内容变化时自动换新文件，避免播放到旧内容。
fn preview_cache_path(dir: &Path, location: &Location, object: &ObjectInfo) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(location.endpoint.as_bytes());
    hasher.update([0]);
    hasher.update(location.bucket.as_bytes());
    hasher.update([0]);
    hasher.update(location.prefix_root.as_bytes());
    hasher.update([0]);
    hasher.update(object.key.as_bytes());
    hasher.update([0]);
    hasher.update(object.etag.as_bytes());
    hasher.update([0]);
    hasher.update(object.size.to_le_bytes());
    hasher.update([0]);
    hasher.update(object.last_modified.as_deref().unwrap_or("").as_bytes());
    let digest = hex::encode(hasher.finalize());
    let name = sanitize_cache_file_name(file_name(&object.key));
    dir.join(format!("{}-{name}", &digest[..16]))
}

/// 把对象键里的文件名清洗成可安全落到临时目录的文件名，保留扩展名供解码器识别。
fn sanitize_cache_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.').trim();
    let base = if trimmed.is_empty() { "media" } else { trimmed };
    if base.chars().count() <= 120 {
        return base.to_string();
    }
    let path = Path::new(base);
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| format!(".{value}"))
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(base);
    let keep = 120usize.saturating_sub(extension.chars().count());
    let shortened: String = stem.chars().take(keep).collect();
    format!("{shortened}{extension}")
}

/// 大音频 / 视频的按需下载提示：未开始、下载中与失败重试三种状态。
fn lazy_media_hint(kind: MediaKind, lazy: &LazyMedia, muted: Hsla, warning: Hsla) -> AnyElement {
    let hint = h_flex()
        .id("s3-media-lazy-hint")
        .test_support()
        .items_center()
        .gap_2();
    if lazy.downloading {
        hint.child(Spinner::new())
            .child(div().text_xs().text_color(muted).child(format!(
                "正在下载{}（{}）…",
                kind.label(),
                format_bytes(lazy.size)
            )))
            .into_any_element()
    } else if let Some(error) = &lazy.error {
        hint.child(
            div()
                .text_xs()
                .text_color(warning)
                .child(format!("下载失败：{error}，再次点击播放重试")),
        )
        .into_any_element()
    } else {
        hint.child(div().text_xs().text_color(muted).child(format!(
            "{}大文件（{}），点击播放时下载到本地缓存",
            kind.label(),
            format_bytes(lazy.size)
        )))
        .into_any_element()
    }
}

impl Drop for S3BrowserView {
    fn drop(&mut self) {
        // 播放中的文件在 Windows 上可能仍被占用；删不掉就交给系统清理临时目录。
        let _ = std::fs::remove_dir_all(&self.preview_cache);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::{SystemTime, UNIX_EPOCH};

    use gpui_kit::TestAppContext;
    use gpui_kit::component::Root;
    use gpui_kit::test::{TestEventExt as _, TestQueryExt as _, TestWindowExt as _};

    use crate::s3::config::RemoteS3;
    use crate::s3::embedded::{EmbeddedRoots, EmbeddedServer};
    use crate::s3::sync::DataDirs;

    struct BrowserShell {
        root: Entity<Root>,
    }

    impl Render for BrowserShell {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.root.clone()
        }
    }

    fn click_label(window: &mut Window, label: &str, cx: &mut App) {
        let bounds = window.find_by_label(label).bounds();
        let target = point(
            bounds.origin.x + bounds.size.width / 2.,
            bounds.origin.y + bounds.size.height / 2.,
        );
        window.pointer_down(target, MouseButton::Left, cx);
        window.pointer_up(target, MouseButton::Left, cx);
    }

    fn object(key: &str, size: u64) -> ObjectInfo {
        ObjectInfo {
            key: key.to_string(),
            size,
            etag: "etag".to_string(),
            last_modified: Some("2026-12-22T10:00:00Z".to_string()),
        }
    }

    #[test]
    fn directory_entries_merges_folders_and_sorts_folders_first() {
        let objects = vec![
            object("github/library.db", 100),
            object("github/attachments/a.png", 10),
            object("github/attachments/b.png", 20),
            object("min-action/data.db", 50),
            object("readme.txt", 5),
        ];
        let root = directory_entries(&objects, "");
        let labels: Vec<&str> = root.iter().map(|entry| entry.label.as_str()).collect();
        assert_eq!(labels, ["github", "min-action", "readme.txt"]);
        assert_eq!(root[0].count, 3);
        assert_eq!(root[0].size, 130);
        assert_eq!(root[0].key, "github/");

        let github = directory_entries(&objects, "github/");
        let labels: Vec<&str> = github.iter().map(|entry| entry.label.as_str()).collect();
        assert_eq!(labels, ["attachments", "library.db"]);
        assert_eq!(github[0].count, 2);
        assert_eq!(github[0].key, "github/attachments/");
        assert!(!github[1].is_dir);
        assert_eq!(github[1].size, 100);
    }

    #[test]
    fn search_matches_any_part_of_the_key_ignoring_case() {
        let objects = vec![
            object("github/library.db", 100),
            object("min-action/attachments/1/Photo.PNG", 20),
            object("min-action/task_content/2/note.txt", 5),
        ];
        let hits = search_entries(&objects, "photo");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].key, "min-action/attachments/1/Photo.PNG");
        let hits = search_entries(&objects, "min-action");
        assert_eq!(hits.len(), 2);
        assert!(search_entries(&objects, "   ").is_empty());
    }

    #[test]
    fn breadcrumb_lists_bucket_then_each_directory() {
        assert_eq!(
            breadcrumb("", "bucket"),
            vec![("bucket".to_string(), String::new())]
        );
        assert_eq!(
            breadcrumb("min-action/attachments/", "bucket"),
            vec![
                ("bucket".to_string(), String::new()),
                ("min-action".to_string(), "min-action/".to_string()),
                (
                    "attachments".to_string(),
                    "min-action/attachments/".to_string()
                ),
            ]
        );
    }

    #[test]
    fn preview_plan_limits_text_and_binary_and_skips_large_images() {
        assert_eq!(preview_plan("empty.txt", 0), PreviewPlan::Empty);
        assert!(matches!(
            preview_plan("notes.txt", 200_000),
            PreviewPlan::Fetch {
                limit: TEXT_PREVIEW_LIMIT,
                kind: PreviewKind::Text
            }
        ));
        assert!(matches!(
            preview_plan("data.db", 200_000),
            PreviewPlan::Fetch {
                limit: BINARY_PREVIEW_LIMIT,
                kind: PreviewKind::Binary
            }
        ));
        assert!(matches!(
            preview_plan("big.png", IMAGE_PREVIEW_LIMIT + 1),
            PreviewPlan::Notice(_)
        ));
        assert!(matches!(
            preview_plan("small.png", 1024),
            PreviewPlan::Fetch {
                limit: 1024,
                kind: PreviewKind::Image
            }
        ));
    }

    #[test]
    fn preview_plan_uses_media_players_for_audio_and_video() {
        assert_eq!(
            preview_plan(
                "min-action/attachments/27/1796027549692955200_0.mp3",
                2_800_000
            ),
            PreviewPlan::Media {
                kind: MediaKind::Audio
            }
        );
        assert_eq!(
            preview_plan("min-action/attachments/27/clip.MP4", 87_400_000),
            PreviewPlan::Media {
                kind: MediaKind::Video
            }
        );
        assert!(matches!(
            preview_plan("image.png", 1024),
            PreviewPlan::Fetch {
                kind: PreviewKind::Image,
                ..
            }
        ));
    }

    #[test]
    fn preview_cache_path_sanitizes_names_and_tracks_object_version() {
        let dir = Path::new("preview-cache");
        let location = Location::default();
        let key = "min-action/attachments/27/录音:1.mp3";
        let first = preview_cache_path(dir, &location, &object(key, 10));
        assert_eq!(first.parent(), Some(dir));
        let name = first.file_name().unwrap().to_string_lossy();
        assert!(
            name.ends_with("录音_1.mp3"),
            "应保留扩展名并清洗非法字符：{name}"
        );
        assert!(!name.contains(':') && !name.contains('/'));
        assert_eq!(first, preview_cache_path(dir, &location, &object(key, 10)));

        let mut updated = object(key, 10);
        updated.etag = "new-etag".to_string();
        assert_ne!(
            first,
            preview_cache_path(dir, &location, &updated),
            "对象内容更新后应换新的缓存文件"
        );

        let mut other_location = Location::default();
        other_location.bucket = "another-bucket".to_string();
        assert_ne!(
            first,
            preview_cache_path(dir, &other_location, &object(key, 10)),
            "切换桶后不应复用旧缓存"
        );
    }

    #[test]
    fn preview_cache_name_truncates_long_names_but_keeps_extension() {
        let long = format!("{}.mp4", "a".repeat(200));
        let safe = sanitize_cache_file_name(&long);
        assert!(safe.chars().count() <= 120);
        assert!(safe.ends_with(".mp4"));
    }

    #[test]
    fn preview_content_handles_text_binary_and_fake_images() {
        let content =
            build_preview_content("a.txt", b"hello\nworld".to_vec(), 11, PreviewKind::Text);
        assert!(matches!(
            content,
            PreviewContent::Text { ref text, truncated: false } if text == "hello\nworld"
        ));

        let content = build_preview_content("a.db", vec![0, 1, 2, 3], 10, PreviewKind::Binary);
        match content {
            PreviewContent::Binary { dump, truncated } => {
                assert!(truncated);
                assert!(dump.starts_with("00000000  00 01 02 03"));
            }
            _ => panic!("二进制内容应生成十六进制预览"),
        }

        let content =
            build_preview_content("fake.png", b"plain text".to_vec(), 10, PreviewKind::Image);
        assert!(matches!(content, PreviewContent::Text { .. }));
    }

    #[test]
    fn modified_time_falls_back_to_raw_text() {
        assert_eq!(format_modified(None), "未知");
        assert_eq!(format_modified(Some("not-a-date")), "not-a-date");
        assert_eq!(format_modified(Some("2026-12-22T10:00:00Z")).len(), 16);
    }

    #[gpui_kit::test]
    fn browser_lists_navigates_previews_and_searches(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos());
        let root =
            std::env::temp_dir().join(format!("ngy-s3-browser-ui-{}-{stamp}", std::process::id()));
        let github = root.join("github");
        let min_action = root.join("min-action");
        std::fs::create_dir_all(github.join("nested")).unwrap();
        std::fs::create_dir_all(&min_action).unwrap();
        std::fs::write(github.join("library.db"), b"SQLite format 3\0\x01\x02").unwrap();
        std::fs::write(
            github.join("nested/readme.txt"),
            b"hello preview\nsecond line",
        )
        .unwrap();
        let manager = StorageManager::load(
            root.join("s3.json"),
            root.join("meta"),
            DataDirs { github, min_action },
            false,
        );
        let manager_for_test = manager.clone();

        let view_slot: Rc<RefCell<Option<Entity<S3BrowserView>>>> = Rc::new(RefCell::new(None));
        let slot = view_slot.clone();
        let handle = cx.add_window(move |window, cx| {
            let view = cx.new(|cx| S3BrowserView::new(Some(manager.clone()), window, cx));
            *slot.borrow_mut() = Some(view.clone());
            BrowserShell {
                root: cx.new(|cx| Root::new(view, window, cx)),
            }
        });
        let handle: gpui_kit::AnyWindowHandle = handle.into();
        cx.run_until_parked();

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("s3-browser-root").is_some(),
                "应显示 S3 浏览页"
            );
            assert!(
                window.try_find_by_label("github 文件夹").is_some(),
                "根目录应列出 github 文件夹"
            );
            click_label(window, "github 文件夹", cx);
        })
        .unwrap();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find_by_label("library.db").is_some(),
                "进入 github 后应列出 library.db"
            );
            assert!(
                window.try_find_by_label("nested 文件夹").is_some(),
                "进入 github 后应列出 nested 文件夹"
            );
            click_label(window, "library.db", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("s3-object-detail").is_some(),
                "选中对象后应显示详情"
            );
            assert!(
                window.try_find("s3-preview-binary").is_some(),
                "SQLite 文件应显示十六进制预览"
            );
            click_label(window, "nested 文件夹", cx);
        })
        .unwrap();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find_by_label("readme.txt").is_some(),
                "进入 nested 后应列出 readme.txt"
            );
            click_label(window, "readme.txt", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("s3-preview-text").is_some(),
                "文本文件应显示文本预览"
            );
            let view = view_slot.borrow().clone().expect("视图已创建");
            view.update(cx, |view, cx| {
                view.search.update(cx, |state, cx| state.focus(window, cx));
            });
            window.input("library", cx);
        })
        .unwrap();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find_by_label("github/library.db").is_some(),
                "搜索应跨目录命中对象"
            );
            assert!(
                window
                    .try_find_by_label("github/nested/readme.txt")
                    .is_none(),
                "不匹配的对象应从搜索结果里消失"
            );
        })
        .unwrap();

        manager_for_test.stop();
        std::fs::remove_dir_all(&root).ok();
    }

    /// 远程 S3 里的音频 / 视频选中后应下载到预览缓存，并显示播放器卡片。
    #[gpui_kit::test]
    fn browser_previews_audio_and_video_with_players(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos());
        let root =
            std::env::temp_dir().join(format!("ngy-s3-media-ui-{}-{stamp}", std::process::id()));
        let local_github = root.join("local/github");
        let local_min_action = root.join("local/min-action");
        let remote_github = root.join("remote/github");
        let remote_min_action = root.join("remote/min-action");
        let remote_meta = root.join("remote/meta");
        for dir in [
            &local_github,
            &local_min_action,
            &remote_github,
            &remote_min_action,
            &remote_meta,
        ] {
            std::fs::create_dir_all(dir).unwrap();
        }
        // 放在附件前缀之外，验证远程媒体会下载到预览缓存；附件前缀的本地缓存
        // 复用由 `cached_media_path` 单独覆盖。
        let remote_dir = remote_meta.join("media");
        std::fs::create_dir_all(&remote_dir).unwrap();
        std::fs::write(remote_dir.join("track.mp3"), b"fake-mp3").unwrap();
        std::fs::write(remote_dir.join("clip.mp4"), b"fake-mp4").unwrap();

        let remote = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: remote_github,
                min_action_dir: remote_min_action,
                meta_dir: remote_meta,
            },
        )
        .unwrap();
        let manager = StorageManager::load(
            root.join("s3.json"),
            root.join("meta"),
            DataDirs {
                github: local_github,
                min_action: local_min_action,
            },
            false,
        );
        manager
            .enable_remote(
                RemoteS3 {
                    endpoint: remote.endpoint().to_string(),
                    region: "us-east-1".to_string(),
                    access_key: "key".to_string(),
                    secret_key: "secret".to_string(),
                    path_style: true,
                },
                "bucket".to_string(),
                String::new(),
            )
            .unwrap();
        let manager_for_test = manager.clone();
        let cache_dir = root.join("preview-cache");

        let view_slot: Rc<RefCell<Option<Entity<S3BrowserView>>>> = Rc::new(RefCell::new(None));
        let slot = view_slot.clone();
        let handle = cx.add_window(move |window, cx| {
            let view = cx.new(|cx| {
                S3BrowserView::new_with_cache(Some(manager.clone()), cache_dir, window, cx)
            });
            *slot.borrow_mut() = Some(view.clone());
            BrowserShell {
                root: cx.new(|cx| Root::new(view, window, cx)),
            }
        });
        let handle: gpui_kit::AnyWindowHandle = handle.into();
        cx.run_until_parked();

        for label in ["media 文件夹"] {
            cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                click_label(window, label, cx);
            })
            .unwrap();
        }

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            click_label(window, "track.mp3", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("seek-audio-0").is_some(),
                "音频应显示播放器卡片而不是十六进制"
            );
            assert!(
                window.try_find("s3-preview-binary").is_none(),
                "音频不应再落到二进制预览"
            );
            click_label(window, "clip.mp4", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("seek-video-0").is_some(),
                "视频应显示视频舞台与控制条"
            );
            assert!(
                window.try_find("seek-audio-0").is_none(),
                "切到视频后不应残留音频卡片"
            );
        })
        .unwrap();

        let cached = std::fs::read_dir(&root.join("preview-cache"))
            .map(|entries| entries.flatten().count())
            .unwrap_or(0);
        assert!(
            cached >= 2,
            "远程音频和视频应下载到预览缓存，实际 {cached} 个"
        );

        manager_for_test.stop();
        drop(remote);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn lazy_media_threshold_is_fifty_megabytes() {
        assert_eq!(LAZY_MEDIA_THRESHOLD, 50 * 1024 * 1024);
    }

    fn preview_cache_count(root: &Path) -> usize {
        std::fs::read_dir(root.join("preview-cache"))
            .map(|entries| entries.flatten().count())
            .unwrap_or(0)
    }

    /// 超过阈值的大音频 / 视频选中时只显示播放器，点击播放后才下载到本地缓存。
    #[gpui_kit::test]
    fn large_media_downloads_only_when_play_is_clicked(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "ngy-s3-lazy-media-ui-{}-{stamp}",
            std::process::id()
        ));
        let local_github = root.join("local/github");
        let local_min_action = root.join("local/min-action");
        let remote_github = root.join("remote/github");
        let remote_min_action = root.join("remote/min-action");
        let remote_meta = root.join("remote/meta");
        for dir in [
            &local_github,
            &local_min_action,
            &remote_github,
            &remote_min_action,
            &remote_meta,
        ] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let remote_dir = remote_meta.join("media");
        std::fs::create_dir_all(&remote_dir).unwrap();
        std::fs::write(remote_dir.join("track.mp3"), b"fake-mp3").unwrap();
        std::fs::write(remote_dir.join("clip.mp4"), b"fake-mp4").unwrap();

        let remote = EmbeddedServer::start(
            "bucket",
            EmbeddedRoots {
                github_dir: remote_github,
                min_action_dir: remote_min_action,
                meta_dir: remote_meta,
            },
        )
        .unwrap();
        let manager = StorageManager::load(
            root.join("s3.json"),
            root.join("meta"),
            DataDirs {
                github: local_github,
                min_action: local_min_action,
            },
            false,
        );
        manager
            .enable_remote(
                RemoteS3 {
                    endpoint: remote.endpoint().to_string(),
                    region: "us-east-1".to_string(),
                    access_key: "key".to_string(),
                    secret_key: "secret".to_string(),
                    path_style: true,
                },
                "bucket".to_string(),
                String::new(),
            )
            .unwrap();
        let manager_for_test = manager.clone();
        let cache_dir = root.join("preview-cache");

        let view_slot: Rc<RefCell<Option<Entity<S3BrowserView>>>> = Rc::new(RefCell::new(None));
        let slot = view_slot.clone();
        let handle = cx.add_window(move |window, cx| {
            let view = cx.new(|cx| {
                // 8 字节的测试对象超过 4 字节阈值，按大文件处理，避免真的写 50 MB。
                S3BrowserView::new_with_options(Some(manager.clone()), cache_dir, 4, window, cx)
            });
            *slot.borrow_mut() = Some(view.clone());
            BrowserShell {
                root: cx.new(|cx| Root::new(view, window, cx)),
            }
        });
        let handle: gpui_kit::AnyWindowHandle = handle.into();
        cx.run_until_parked();

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            click_label(window, "media 文件夹", cx);
        })
        .unwrap();

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            click_label(window, "track.mp3", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("seek-audio-0").is_some(),
                "大音频也应显示播放器卡片"
            );
            assert!(
                window.try_find("s3-media-lazy-hint").is_some(),
                "应提示点击播放时才下载"
            );
            assert_eq!(preview_cache_count(&root), 0, "选中大音频时不应提前下载");
            window.click("audio-toggle-0", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                preview_cache_count(&root),
                1,
                "点击音频播放后才下载到本地缓存"
            );
            assert!(
                window.try_find("s3-media-lazy-hint").is_none(),
                "音频下载完成后按需下载提示应消失"
            );
            click_label(window, "clip.mp4", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("seek-video-0").is_some(),
                "大视频也应显示播放器卡片"
            );
            assert!(
                window.try_find("s3-media-lazy-hint").is_some(),
                "大视频应提示点击播放时才下载"
            );
            assert_eq!(preview_cache_count(&root), 1, "切换到大视频时不应立即下载");
            window.click("media-play-0", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                preview_cache_count(&root),
                2,
                "点击视频播放后才下载到本地缓存"
            );
            assert!(
                window.try_find("s3-media-lazy-hint").is_none(),
                "视频下载完成后按需下载提示应消失"
            );
        })
        .unwrap();

        manager_for_test.stop();
        drop(remote);
        std::fs::remove_dir_all(&root).ok();
    }

    /// 路径较深时，面包屑必须在左侧面板内换行/裁切，不能横向顶出面板。
    #[gpui_kit::test]
    fn breadcrumb_stays_inside_the_list_panel_when_the_path_is_deep(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos());
        let root =
            std::env::temp_dir().join(format!("ngy-s3-crumb-ui-{}-{stamp}", std::process::id()));
        let github = root.join("github");
        let min_action = root.join("min-action");
        std::fs::create_dir_all(github.join("attachments/27")).unwrap();
        std::fs::create_dir_all(&min_action).unwrap();
        std::fs::write(github.join("attachments/27/clip.mp4"), b"video").unwrap();
        let manager = StorageManager::load(
            root.join("s3.json"),
            root.join("meta"),
            DataDirs { github, min_action },
            false,
        );
        let manager_for_test = manager.clone();

        let view_slot: Rc<RefCell<Option<Entity<S3BrowserView>>>> = Rc::new(RefCell::new(None));
        let slot = view_slot.clone();
        let handle = cx.add_window(move |window, cx| {
            let view = cx.new(|cx| S3BrowserView::new(Some(manager.clone()), window, cx));
            *slot.borrow_mut() = Some(view.clone());
            BrowserShell {
                root: cx.new(|cx| Root::new(view, window, cx)),
            }
        });
        let handle: gpui_kit::AnyWindowHandle = handle.into();
        cx.run_until_parked();

        for label in ["github 文件夹", "attachments 文件夹", "27 文件夹"] {
            cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                click_label(window, label, cx);
            })
            .unwrap();
        }

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let column = window.find("s3-list-column").bounds();
            let breadcrumb = window.find("s3-breadcrumb").bounds();
            let current = window.find("s3-crumb-current").bounds();
            assert!(
                breadcrumb.right() <= column.right() + px(0.5),
                "面包屑容器不应超出左侧面板：crumb={breadcrumb:?} column={column:?}"
            );
            assert!(
                current.right() <= column.right() + px(0.5),
                "当前目录名不应超出左侧面板：crumb={current:?} column={column:?}"
            );
            assert!(
                current.origin.x >= column.origin.x,
                "当前目录名应位于左侧面板内：crumb={current:?} column={column:?}"
            );
        })
        .unwrap();

        manager_for_test.stop();
        std::fs::remove_dir_all(&root).ok();
    }
}
