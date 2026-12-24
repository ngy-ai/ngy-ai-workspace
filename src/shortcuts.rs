//! 应用级快捷键：命令清单、录制校验、持久化与 GPUI 键位同步。
//!
//! [`ShortcutId`] 是唯一命令清单：设置页、工具提示和真实键位都从它派生，
//! 避免界面显示的快捷键与实际生效的按键各说各话。用户改动只把与默认值不同的
//! 项写进配置目录的 `shortcuts.json`；文件缺失、损坏或条目非法时都回退到默认值。

use std::any::TypeId;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::kbd::Kbd;
use gpui_kit::*;
use serde::{Deserialize, Serialize};

use crate::shared::store;
use crate::workbench::{FocusSearch, Refresh, ShowMentions, ShowSingleChats};

actions!(
    workspace,
    [
        OpenCommandPalette,
        ShowDingTalk,
        ShowActions,
        ShowToolbox,
        ShowGallery,
        ShowGithub,
        ShowSettings,
        ShowS3,
    ]
);

/// 配置目录里的快捷键覆盖文件。
const SHORTCUTS_FILE: &str = "shortcuts.json";

/// 快捷键生效的键位上下文。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutScope {
    /// 整个工作台窗口都能触发。
    Workspace,
    /// 只有焦点位于钉钉工作台时才触发。
    Workbench,
}

impl ShortcutScope {
    pub const ALL: [Self; 2] = [Self::Workspace, Self::Workbench];

    pub fn label(self) -> &'static str {
        match self {
            Self::Workspace => "工作台",
            Self::Workbench => "钉钉页面",
        }
    }

    fn context(self) -> Option<&'static str> {
        match self {
            Self::Workspace => None,
            Self::Workbench => Some("Workbench"),
        }
    }
}

/// 可配置快捷键的应用命令。声明顺序就是设置页里的展示顺序。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShortcutId {
    OpenCommandPalette,
    ShowDingTalk,
    ShowActions,
    ShowToolbox,
    ShowGallery,
    ShowGithub,
    ShowSettings,
    ShowS3,
    RefreshWorkbench,
    FocusWorkbenchSearch,
    ShowMentions,
    ShowSingleChats,
}

impl ShortcutId {
    pub const ALL: [Self; 12] = [
        Self::OpenCommandPalette,
        Self::ShowDingTalk,
        Self::ShowActions,
        Self::ShowToolbox,
        Self::ShowGallery,
        Self::ShowGithub,
        Self::ShowSettings,
        Self::ShowS3,
        Self::RefreshWorkbench,
        Self::FocusWorkbenchSearch,
        Self::ShowMentions,
        Self::ShowSingleChats,
    ];

    /// 持久化用的稳定标识，不能随界面文案变化。
    pub fn key(self) -> &'static str {
        match self {
            Self::OpenCommandPalette => "open_command_palette",
            Self::ShowDingTalk => "show_dingtalk",
            Self::ShowActions => "show_actions",
            Self::ShowToolbox => "show_toolbox",
            Self::ShowGallery => "show_gallery",
            Self::ShowGithub => "show_github",
            Self::ShowSettings => "show_settings",
            Self::ShowS3 => "show_s3",
            Self::RefreshWorkbench => "refresh_workbench",
            Self::FocusWorkbenchSearch => "focus_workbench_search",
            Self::ShowMentions => "show_mentions",
            Self::ShowSingleChats => "show_single_chats",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::OpenCommandPalette => "打开命令面板",
            Self::ShowDingTalk => "钉钉",
            Self::ShowActions => "最小行动",
            Self::ShowToolbox => "开发工具",
            Self::ShowGallery => "组件示例",
            Self::ShowGithub => "GitHub 仓库",
            Self::ShowSettings => "设置",
            Self::ShowS3 => "S3 存储",
            Self::RefreshWorkbench => "刷新钉钉",
            Self::FocusWorkbenchSearch => "聚焦搜索",
            Self::ShowMentions => "查看 @我 / @所有人",
            Self::ShowSingleChats => "查看单聊",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::OpenCommandPalette => "搜索并打开组件示例、Toy 工具或 GitHub 仓库",
            Self::ShowDingTalk => "切换到钉钉工作台",
            Self::ShowActions => "切换到最小行动",
            Self::ShowToolbox => "切换到开发工具",
            Self::ShowGallery => "切换到组件示例",
            Self::ShowGithub => "切换到 GitHub 仓库",
            Self::ShowSettings => "切换到设置",
            Self::ShowS3 => "浏览 S3 存储中的对象",
            Self::RefreshWorkbench => "重新读取钉钉数据",
            Self::FocusWorkbenchSearch => "聚焦当前钉钉列表的搜索框",
            Self::ShowMentions => "切到钉钉「@我 / @所有人」列表",
            Self::ShowSingleChats => "切到钉钉「单聊」列表",
        }
    }

    pub fn scope(self) -> ShortcutScope {
        match self {
            Self::RefreshWorkbench
            | Self::FocusWorkbenchSearch
            | Self::ShowMentions
            | Self::ShowSingleChats => ShortcutScope::Workbench,
            _ => ShortcutScope::Workspace,
        }
    }

    fn default_binding(self) -> Option<&'static str> {
        match self {
            Self::OpenCommandPalette => Some("secondary-shift-p"),
            Self::ShowDingTalk => Some("alt-1"),
            Self::ShowActions => Some("alt-2"),
            Self::ShowToolbox => Some("alt-3"),
            Self::ShowGallery => Some("alt-4"),
            Self::ShowGithub => Some("alt-5"),
            Self::ShowSettings => Some("alt-6"),
            Self::ShowS3 => Some("alt-7"),
            Self::RefreshWorkbench => Some("f5"),
            Self::FocusWorkbenchSearch => Some("ctrl-f"),
            Self::ShowMentions => Some("ctrl-1"),
            Self::ShowSingleChats => Some("ctrl-2"),
        }
    }

    fn default_shortcut(self, os: OperatingSystem) -> Option<Shortcut> {
        self.default_binding()
            .map(|raw| Shortcut::parse(raw, os).expect("默认快捷键必须合法"))
    }

    fn action(self) -> Box<dyn Action> {
        match self {
            Self::OpenCommandPalette => Box::new(OpenCommandPalette),
            Self::ShowDingTalk => Box::new(ShowDingTalk),
            Self::ShowActions => Box::new(ShowActions),
            Self::ShowToolbox => Box::new(ShowToolbox),
            Self::ShowGallery => Box::new(ShowGallery),
            Self::ShowGithub => Box::new(ShowGithub),
            Self::ShowSettings => Box::new(ShowSettings),
            Self::ShowS3 => Box::new(ShowS3),
            Self::RefreshWorkbench => Box::new(Refresh),
            Self::FocusWorkbenchSearch => Box::new(FocusSearch),
            Self::ShowMentions => Box::new(ShowMentions),
            Self::ShowSingleChats => Box::new(ShowSingleChats),
        }
    }
}

/// 一条经过校验的快捷键。内部保存跨平台规范化后的写法（如 `secondary-shift-p`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    canonical: String,
}

impl Shortcut {
    /// 解析并规范化快捷键写法。`secondary` 会按当前平台解析为 Ctrl / Cmd。
    pub fn parse(raw: &str, os: OperatingSystem) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("快捷键不能为空".to_string());
        }
        let keystroke =
            Keystroke::parse_with_os(trimmed, os).map_err(|_| "无法识别这个快捷键".to_string())?;
        Self::from_keystroke(&keystroke, os)
    }

    /// 把录制到的按键转换成可保存的快捷键；不合规时返回可以直接展示的原因。
    pub fn from_keystroke(keystroke: &Keystroke, os: OperatingSystem) -> Result<Self, String> {
        let modifiers = keystroke.modifiers;
        let key = keystroke.key.trim();
        if key.is_empty() {
            return Err("请按下一个具体按键".to_string());
        }
        if keystroke.is_modifier_key() {
            return Err("请按下一个具体按键，而不只是修饰键".to_string());
        }
        if !modifiers.modified() && key.eq_ignore_ascii_case("escape") {
            return Err("Esc 用于取消，不能设为快捷键".to_string());
        }

        let is_mac = os == OperatingSystem::Mac;
        let lower_key = key.to_ascii_lowercase();
        let function_key = is_function_key(key);
        let has_primary_modifier =
            modifiers.control || modifiers.alt || modifiers.platform || modifiers.function;
        if !has_primary_modifier && !function_key {
            return Err(format!(
                "快捷键需要 {} 修饰键（F1–F12 可单独使用）",
                modifier_hint(os)
            ));
        }
        if modifiers.alt
            && key.eq_ignore_ascii_case("f4")
            && !modifiers.control
            && !modifiers.platform
            && !modifiers.shift
            && !modifiers.function
        {
            return Err("Alt+F4 是系统关闭窗口快捷键".to_string());
        }
        if modifiers.alt
            && key.eq_ignore_ascii_case("tab")
            && !modifiers.control
            && !modifiers.platform
            && !modifiers.shift
            && !modifiers.function
        {
            return Err("Alt+Tab 是系统切换窗口快捷键".to_string());
        }

        // 文本编辑快捷键一旦被全局命令占用，选中文字后复制、粘贴等操作就会失效。
        let primary = if is_mac {
            modifiers.platform
        } else {
            modifiers.control
        };
        let other_primary = if is_mac {
            modifiers.control
        } else {
            modifiers.platform
        };
        let editing_shortcut = primary
            && !modifiers.alt
            && !modifiers.function
            && !other_primary
            && match lower_key.as_str() {
                "c" | "v" | "x" | "a" | "y" => !modifiers.shift,
                "z" => true,
                _ => false,
            };
        if editing_shortcut {
            return Err("该组合键用于文本编辑，不能设为命令快捷键".to_string());
        }

        let mut parts: Vec<String> = Vec::new();
        if modifiers.function {
            parts.push("fn".to_string());
        }
        let secondary = if is_mac {
            modifiers.platform
        } else {
            modifiers.control
        };
        if secondary {
            parts.push("secondary".to_string());
        }
        if is_mac && modifiers.control {
            parts.push("ctrl".to_string());
        }
        if modifiers.alt {
            parts.push("alt".to_string());
        }
        if !is_mac && modifiers.platform {
            parts.push("win".to_string());
        }
        if modifiers.shift {
            parts.push("shift".to_string());
        }
        parts.push(lower_key);

        let canonical = parts.join("-");
        Keystroke::parse_with_os(&canonical, os).map_err(|_| "无法识别这个按键组合".to_string())?;
        Ok(Self { canonical })
    }

    /// 规范化后的写法，用于比较冲突和写入配置。
    pub fn canonical(&self) -> &str {
        &self.canonical
    }

    /// 解析成 GPUI 的按键表示，供 `Kbd` 与键位绑定使用。
    pub fn keystroke(&self, os: OperatingSystem) -> Keystroke {
        Keystroke::parse_with_os(&self.canonical, os).expect("已校验的快捷键应能解析")
    }

    /// 面向用户的平台快捷键文案，例如 `Ctrl+Shift+P`。
    pub fn label(&self, os: OperatingSystem) -> String {
        Kbd::format(&self.keystroke(os))
    }
}

/// 设置页提示里使用的修饰键名称。
pub fn modifier_hint(os: OperatingSystem) -> &'static str {
    if os == OperatingSystem::Mac {
        "⌘、⌃ 或 ⌥"
    } else {
        "Ctrl、Alt 或 Win"
    }
}

fn is_function_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower
        .strip_prefix('f')
        .and_then(|number| number.parse::<u8>().ok())
        .is_some_and(|number| (1..=24).contains(&number))
}

/// 当前生效的快捷键集合与持久化位置。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShortcutSettings {
    /// 只保存与默认值不同的项；`None` 表示用户主动清除了默认绑定。
    overrides: BTreeMap<ShortcutId, Option<Shortcut>>,
    /// `None` 表示只改内存（测试或尚未初始化持久化时）。
    path: Option<PathBuf>,
}

impl Global for ShortcutSettings {}

impl ShortcutSettings {
    /// 当前生效的快捷键；被清除的绑定返回 `None`。
    pub fn binding(&self, id: ShortcutId, os: OperatingSystem) -> Option<Shortcut> {
        match self.overrides.get(&id) {
            Some(value) => value.clone(),
            None => id.default_shortcut(os),
        }
    }

    pub fn is_overridden(&self, id: ShortcutId) -> bool {
        self.overrides.contains_key(&id)
    }

    pub fn has_overrides(&self) -> bool {
        !self.overrides.is_empty()
    }

    fn with_binding(&self, id: ShortcutId, value: Option<Shortcut>, os: OperatingSystem) -> Self {
        let mut next = self.clone();
        if value == id.default_shortcut(os) {
            next.overrides.remove(&id);
        } else {
            next.overrides.insert(id, value);
        }
        next
    }

    fn reset_all(&self) -> Self {
        Self {
            overrides: BTreeMap::new(),
            path: self.path.clone(),
        }
    }

    fn stored(&self) -> StoredShortcuts {
        StoredShortcuts {
            bindings: self
                .overrides
                .iter()
                .map(|(id, value)| {
                    (
                        id.key().to_string(),
                        value
                            .as_ref()
                            .map(|shortcut| shortcut.canonical().to_string()),
                    )
                })
                .collect(),
        }
    }

    fn from_stored(stored: StoredShortcuts, os: OperatingSystem, path: Option<PathBuf>) -> Self {
        let mut overrides = BTreeMap::new();
        for id in ShortcutId::ALL {
            let Some(raw) = stored.bindings.get(id.key()) else {
                continue;
            };
            let value = match raw {
                Some(text) => match Shortcut::parse(text, os) {
                    Ok(shortcut) => Some(shortcut),
                    // 单条写坏只丢这一条，其它有效设置和默认值照常生效。
                    Err(_) => continue,
                },
                None => None,
            };
            if value != id.default_shortcut(os) {
                overrides.insert(id, value);
            }
        }
        Self { overrides, path }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct StoredShortcuts {
    #[serde(default)]
    bindings: BTreeMap<String, Option<String>>,
}

fn load_from(path: &Path, os: OperatingSystem) -> ShortcutSettings {
    let stored = fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<StoredShortcuts>(&text).ok())
        .unwrap_or_default();
    ShortcutSettings::from_stored(stored, os, Some(path.to_path_buf()))
}

fn save_to(path: &Path, settings: &ShortcutSettings) -> Result<(), String> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|error| format!("创建配置目录失败：{error}"))?;
    }
    let text = serde_json::to_string_pretty(&settings.stored())
        .map_err(|error| format!("序列化快捷键失败：{error}"))?;
    fs::write(path, text).map_err(|error| format!("写入 {} 失败：{error}", path.display()))
}

/// 启动时调用一次：读取配置目录里的快捷键覆盖并安装到 GPUI 键位表。
pub fn init(cx: &mut App) {
    let os = cx.platform_info().os;
    let path = store::config_dir().join(SHORTCUTS_FILE);
    let settings = load_from(&path, os);
    cx.set_global(settings.clone());
    install_bindings(&settings, cx);
}

/// 测试用：只安装默认快捷键，不读写用户的配置目录。
#[cfg(test)]
pub(crate) fn install_defaults(cx: &mut App) {
    let settings = ShortcutSettings::default();
    cx.set_global(settings.clone());
    install_bindings(&settings, cx);
}

/// 当前生效的设置；尚未初始化时返回纯默认值。
pub fn current(cx: &App) -> ShortcutSettings {
    cx.try_global::<ShortcutSettings>()
        .cloned()
        .unwrap_or_default()
}

pub fn binding(cx: &App, id: ShortcutId) -> Option<Shortcut> {
    current(cx).binding(id, cx.platform_info().os)
}

/// 面向工具提示的快捷键文案；未设置时返回 `None`。
pub fn binding_label(cx: &App, id: ShortcutId) -> Option<String> {
    binding(cx, id).map(|shortcut| shortcut.label(cx.platform_info().os))
}

fn conflict_in(
    settings: &ShortcutSettings,
    id: ShortcutId,
    candidate: &Shortcut,
    os: OperatingSystem,
) -> Option<ShortcutId> {
    ShortcutId::ALL
        .into_iter()
        .find(|other| *other != id && settings.binding(*other, os).as_ref() == Some(candidate))
}

/// 新快捷键是否和另一条可配置命令冲突。
pub fn conflict(cx: &App, id: ShortcutId, candidate: &Shortcut) -> Option<ShortcutId> {
    conflict_in(&current(cx), id, candidate, cx.platform_info().os)
}

/// 修改一条快捷键并立即生效。写盘失败时不改变当前内存与键位。
pub fn set_binding(id: ShortcutId, value: Option<Shortcut>, cx: &mut App) -> Result<(), String> {
    let os = cx.platform_info().os;
    let current = current(cx);
    let next = current.with_binding(id, value, os);
    if let Some(path) = &next.path {
        save_to(path, &next)?;
    }
    cx.set_global(next.clone());
    install_bindings(&next, cx);
    Ok(())
}

/// 把一条快捷键恢复为默认值。
pub fn reset_binding(id: ShortcutId, cx: &mut App) -> Result<(), String> {
    let os = cx.platform_info().os;
    set_binding(id, id.default_shortcut(os), cx)
}

/// 把所有快捷键恢复为默认值。
pub fn reset_all(cx: &mut App) -> Result<(), String> {
    let current = current(cx);
    let next = current.reset_all();
    if let Some(path) = &next.path {
        save_to(path, &next)?;
    }
    cx.set_global(next.clone());
    install_bindings(&next, cx);
    Ok(())
}

/// 用新设置替换应用级键位，同时保留 GPUI Kit 与其它模块注册的键位。
fn install_bindings(settings: &ShortcutSettings, cx: &mut App) {
    let os = cx.platform_info().os;
    let preserved: Vec<KeyBinding> = {
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        keymap
            .bindings()
            .filter(|binding| !is_managed_action(binding.action()))
            .cloned()
            .collect()
    };

    let mut bindings = preserved;
    for id in ShortcutId::ALL {
        let Some(shortcut) = settings.binding(id, os) else {
            continue;
        };
        let context = id.scope().context().map(|context| {
            Rc::new(KeyBindingContextPredicate::parse(context).expect("快捷键上下文必须合法"))
        });
        match KeyBinding::load(shortcut.canonical(), id.action(), context, false, None, cx) {
            Ok(binding) => bindings.push(binding),
            Err(error) => eprintln!(
                "[shortcuts] 无法绑定「{}」({}): {error}",
                id.label(),
                shortcut.canonical()
            ),
        }
    }

    cx.clear_key_bindings();
    cx.bind_keys(bindings);
}

fn is_managed_action(action: &dyn Action) -> bool {
    let type_id = action.as_any().type_id();
    [
        TypeId::of::<OpenCommandPalette>(),
        TypeId::of::<ShowDingTalk>(),
        TypeId::of::<ShowActions>(),
        TypeId::of::<ShowToolbox>(),
        TypeId::of::<ShowGallery>(),
        TypeId::of::<ShowGithub>(),
        TypeId::of::<ShowSettings>(),
        TypeId::of::<ShowS3>(),
        TypeId::of::<Refresh>(),
        TypeId::of::<FocusSearch>(),
        TypeId::of::<ShowMentions>(),
        TypeId::of::<ShowSingleChats>(),
    ]
    .contains(&type_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "ngy-shortcuts-{name}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn keystroke(key: &str, modifiers: Modifiers) -> Keystroke {
        Keystroke {
            key: key.to_string(),
            key_char: None,
            modifiers,
        }
    }

    #[test]
    fn defaults_are_unique_and_valid() {
        let mut seen = std::collections::HashSet::new();
        for id in ShortcutId::ALL {
            let raw = id.default_binding().expect("每条内置命令都应有默认快捷键");
            let shortcut = Shortcut::parse(raw, OperatingSystem::Windows).expect("默认快捷键合法");
            assert!(
                seen.insert(shortcut.canonical().to_string()),
                "默认快捷键重复：{}",
                shortcut.canonical()
            );
        }
        assert_eq!(seen.len(), ShortcutId::ALL.len());
    }

    #[test]
    fn validation_normalizes_primary_modifier_and_rejects_unsafe_keys() {
        let ctrl_shift_p = keystroke(
            "p",
            Modifiers {
                control: true,
                shift: true,
                ..Modifiers::default()
            },
        );
        let shortcut = Shortcut::from_keystroke(&ctrl_shift_p, OperatingSystem::Windows).unwrap();
        assert_eq!(shortcut.canonical(), "secondary-shift-p");
        assert_eq!(
            Shortcut::parse("ctrl-shift-p", OperatingSystem::Windows)
                .unwrap()
                .canonical(),
            "secondary-shift-p"
        );

        let bare = keystroke("a", Modifiers::default());
        assert!(Shortcut::from_keystroke(&bare, OperatingSystem::Windows).is_err());
        let escape = keystroke("escape", Modifiers::default());
        assert!(Shortcut::from_keystroke(&escape, OperatingSystem::Windows).is_err());
        let modifier_only = keystroke("control", Modifiers::default());
        assert!(Shortcut::from_keystroke(&modifier_only, OperatingSystem::Windows).is_err());
        let alt_f4 = keystroke(
            "f4",
            Modifiers {
                alt: true,
                ..Modifiers::default()
            },
        );
        assert!(Shortcut::from_keystroke(&alt_f4, OperatingSystem::Windows).is_err());
        let f5 = keystroke("f5", Modifiers::default());
        assert_eq!(
            Shortcut::from_keystroke(&f5, OperatingSystem::Windows)
                .unwrap()
                .canonical(),
            "f5"
        );
        let ctrl_c = keystroke(
            "c",
            Modifiers {
                control: true,
                ..Modifiers::default()
            },
        );
        assert!(Shortcut::from_keystroke(&ctrl_c, OperatingSystem::Windows).is_err());
        let ctrl_shift_z = keystroke(
            "z",
            Modifiers {
                control: true,
                shift: true,
                ..Modifiers::default()
            },
        );
        assert!(Shortcut::from_keystroke(&ctrl_shift_z, OperatingSystem::Windows).is_err());
    }

    #[test]
    fn overrides_round_trip_and_broken_file_falls_back_to_defaults() {
        let dir = temp_dir("round-trip");
        let path = dir.join("shortcuts.json");
        let os = OperatingSystem::Windows;
        let original = ShortcutSettings::default()
            .with_binding(
                ShortcutId::OpenCommandPalette,
                Some(Shortcut::parse("secondary-alt-k", os).unwrap()),
                os,
            )
            .with_binding(ShortcutId::ShowMentions, None, os);
        save_to(&path, &original).unwrap();

        let loaded = load_from(&path, os);
        assert_eq!(
            loaded
                .binding(ShortcutId::OpenCommandPalette, os)
                .unwrap()
                .canonical(),
            "secondary-alt-k"
        );
        assert_eq!(loaded.binding(ShortcutId::ShowMentions, os), None);
        assert!(loaded.is_overridden(ShortcutId::OpenCommandPalette));
        assert!(loaded.is_overridden(ShortcutId::ShowMentions));

        fs::write(&path, "{ 这不是 json").unwrap();
        let broken = load_from(&path, os);
        for id in ShortcutId::ALL {
            assert_eq!(
                broken.binding(id, os),
                id.default_shortcut(os),
                "坏文件应让「{}」回退到默认值",
                id.label()
            );
        }
        assert!(!broken.has_overrides());

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn matching_a_default_removes_the_override() {
        let os = OperatingSystem::Windows;
        let settings = ShortcutSettings::default();
        let custom = settings.with_binding(
            ShortcutId::ShowGallery,
            Some(Shortcut::parse("secondary-alt-g", os).unwrap()),
            os,
        );
        assert!(custom.is_overridden(ShortcutId::ShowGallery));

        let restored = custom.with_binding(
            ShortcutId::ShowGallery,
            Some(Shortcut::parse("alt-4", os).unwrap()),
            os,
        );
        assert!(!restored.is_overridden(ShortcutId::ShowGallery));
        assert_eq!(restored, ShortcutSettings::default());
    }

    #[test]
    fn conflict_detection_ignores_the_same_command() {
        let os = OperatingSystem::Windows;
        let settings = ShortcutSettings::default();
        let candidate = Shortcut::parse("alt-1", os).unwrap();
        assert_eq!(
            conflict_in(&settings, ShortcutId::OpenCommandPalette, &candidate, os),
            Some(ShortcutId::ShowDingTalk)
        );
        assert_eq!(
            conflict_in(&settings, ShortcutId::ShowDingTalk, &candidate, os),
            None
        );
    }

    #[test]
    fn reset_all_restores_every_default_binding() {
        let os = OperatingSystem::Windows;
        let settings = ShortcutSettings::default()
            .with_binding(
                ShortcutId::OpenCommandPalette,
                Some(Shortcut::parse("secondary-alt-k", os).unwrap()),
                os,
            )
            .with_binding(ShortcutId::ShowMentions, None, os);
        assert!(settings.has_overrides());

        let reset = settings.reset_all();
        assert!(!reset.has_overrides());
        for id in ShortcutId::ALL {
            assert_eq!(reset.binding(id, os), id.default_shortcut(os));
        }
    }

    #[gpui_kit::test]
    fn reapplying_keeps_builtin_bindings_and_replaces_old_app_bindings(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            install_defaults(cx);

            let non_managed_before = cx
                .key_bindings()
                .borrow()
                .bindings()
                .filter(|binding| !is_managed_action(binding.action()))
                .count();
            assert!(non_managed_before > 0, "GPUI Kit 自带键位应被保留");

            let next = Shortcut::parse("secondary-alt-k", OperatingSystem::Windows).unwrap();
            set_binding(ShortcutId::OpenCommandPalette, Some(next), cx).unwrap();

            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            for (action_name, expected) in [
                ("workbench::Refresh", "f5"),
                ("workbench::FocusSearch", "ctrl-f"),
                ("workbench::ShowMentions", "ctrl-1"),
                ("workbench::ShowSingleChats", "ctrl-2"),
            ] {
                let keys: Vec<_> = keymap
                    .bindings()
                    .filter(|binding| binding.action().name() == action_name)
                    .map(|binding| binding.keystrokes()[0].unparse(OperatingSystem::Windows))
                    .collect();
                assert_eq!(keys, vec![expected], "{action_name} 的默认键位应保留");
            }
            let non_managed_after = keymap
                .bindings()
                .filter(|binding| !is_managed_action(binding.action()))
                .count();
            assert_eq!(non_managed_after, non_managed_before);

            let bindings: Vec<_> = keymap
                .bindings()
                .filter(|binding| binding.action().name() == "workspace::OpenCommandPalette")
                .collect();
            assert_eq!(bindings.len(), 1, "旧的应用快捷键必须被替换掉");
            assert_eq!(
                bindings[0].keystrokes()[0].unparse(OperatingSystem::Windows),
                "ctrl-alt-k"
            );
        });
    }
}
