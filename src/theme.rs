//! 主题管理：GitHub 风格的跟随系统 / 亮 / 暗主题，切换与持久化。
//!
//! 启动时在 `gpui_kit::init(cx)` 之后调 [`install`] 把内置主题配置装进
//! 注册表并切到已保存的模式。顶栏的切换按钮调 [`toggle`]，
//! 设置页里的外观面板调 [`apply`]。
//!
//! 各视图在自己的 `new()` 里 `cx.observe_global::<gpui_base::Theme>`
//! 订阅基础主题的全局变更——[`apply`] 里的 `set_global` 会唤醒它们重绘。

use gpui_kit::component::theme::ThemeMode;
use gpui_kit::component::{Theme, ThemeRegistry};
use gpui_kit::*;

/// 业务层主题枚举。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AppTheme {
    #[default]
    Light,
    Dark,
    System,
}

impl AppTheme {
    pub fn toggle(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
            Self::System => Self::Light,
        }
    }

    /// 从持久化字符串还原；空串或未知值回退到 Light。
    pub fn from_stored(s: &str) -> Self {
        match s {
            "dark" => Self::Dark,
            "system" => Self::System,
            _ => Self::Light,
        }
    }

    pub fn as_stored(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }
}

/// 把内置 GitHub 风格主题配置装进注册表。
///
/// 必须在 `gpui_kit::init(cx)` 之后调用。
pub fn install(cx: &mut App) {
    ThemeRegistry::global_mut(cx)
        .load_themes_from_str(GITHUB_THEME_JSON)
        .ok();

    let registry = ThemeRegistry::global(cx);
    let light_key: gpui_kit::SharedString = "GitHub Light".into();
    let dark_key: gpui_kit::SharedString = "GitHub Dark".into();

    let light = registry
        .themes()
        .get(&light_key)
        .cloned()
        .unwrap_or_else(|| registry.default_light_theme().clone());
    let dark = registry
        .themes()
        .get(&dark_key)
        .cloned()
        .unwrap_or_else(|| registry.default_dark_theme().clone());

    let theme = Theme::global_mut(cx);
    theme.light_theme = light;
    theme.dark_theme = dark;
}

/// 启动时设置初始主题（窗口尚未创建，不需要刷新窗口）。
pub fn initial_setup(cx: &mut App) {
    install(cx);
    let mode = initial_mode();
    apply(mode, None, cx);
}

/// 当前是暗色模式吗。
pub fn is_dark(cx: &App) -> bool {
    Theme::global(cx).is_dark()
}

/// 在按钮回调里切换主题并刷新当前窗口。
///
/// `on_click` 的签名是 `Fn(&mut Window, &mut App)`，两个参数都拿到。
pub fn toggle(window: &mut Window, cx: &mut App) {
    let current = if is_dark(cx) {
        AppTheme::Dark
    } else {
        AppTheme::Light
    };
    let new_mode = current.toggle();
    apply(new_mode, Some(window), cx);
    persist(new_mode);
}

/// 在设置页里应用指定的主题并刷新窗口。
pub fn apply(mode: AppTheme, window: Option<&mut Window>, cx: &mut App) {
    let resolved = match mode {
        AppTheme::Light => {
            cx.set_window_appearance(Some(WindowAppearance::Light));
            ThemeMode::Light
        }
        AppTheme::Dark => {
            cx.set_window_appearance(Some(WindowAppearance::Dark));
            ThemeMode::Dark
        }
        AppTheme::System => {
            cx.set_window_appearance(None);
            cx.window_appearance().into()
        }
    };
    Theme::change(resolved, window, cx);
}

/// 从配置目录读回上次记住的选择；没记过就默认 Light。
pub fn initial_mode() -> AppTheme {
    current_mode()
}

/// 当前保存的主题偏好；没记过就默认 Light。
pub fn current_mode() -> AppTheme {
    crate::shared::store::read_theme_choice()
        .as_deref()
        .map(AppTheme::from_stored)
        .unwrap_or_default()
}

/// 把明确选择写进配置目录，下次启动跟着走。
pub fn persist(mode: AppTheme) {
    crate::shared::store::write_theme_choice(mode.as_stored()).ok();
}

// ---- 内嵌的 GitHub 风格主题 JSON ----
//
// 配色取自 GitHub Design System 官方色值：
//   亮色  主色 #0969da，背景 #ffffff
//   暗色  主色 #388bfd，背景 #0d1117
//
// 所有需要跨模式区分的颜色都两种模式各写一遍，
// 保证切模式时对应字段一定会被覆盖，不会残留另一种模式的值。
const GITHUB_THEME_JSON: &str = r##"
{
  "name": "GitHub",
  "author": "ngy-ai-workspace",
  "themes": [
    {
      "is_default": false,
      "name": "GitHub Light",
      "mode": "light",
      "radius": 6,
      "radius.lg": 10,
      "shadow": true,
      "colors": {
        "background": "#ffffff",
        "foreground": "#1f2328",
        "border": "#d0d7de",
        "input.border": "#d0d7de",
        "ring": "#0969da",
        "link": "#0969da",
        "link.active": "#0550ae",
        "link.hover": "#0969da",

        "primary.background": "#0969da",
        "primary.foreground": "#ffffff",
        "primary.hover.background": "#0550ae",
        "primary.active.background": "#034389",

        "secondary.background": "#f6f8fa",
        "secondary.foreground": "#1f2328",
        "secondary.hover.background": "#eaeef2",
        "secondary.active.background": "#d0d7de",

        "muted.background": "#f6f8fa",
        "muted.foreground": "#656d76",

        "accent.background": "#eaeef2",
        "accent.foreground": "#1f2328",

        "danger.background": "#d1242f",
        "danger.foreground": "#ffffff",
        "danger.hover.background": "#c22331",
        "danger.active.background": "#a40e27",

        "success.background": "#1a7f37",
        "success.foreground": "#ffffff",
        "success.hover.background": "#2da44e",
        "success.active.background": "#1a7f37",

        "warning.background": "#9a6700",
        "warning.foreground": "#ffffff",
        "warning.hover.background": "#bb8009",
        "warning.active.background": "#7a5500",

        "info.background": "#0969da",
        "info.foreground": "#ffffff",
        "info.hover.background": "#0550ae",

        "sidebar.background": "#f6f8fa",
        "sidebar.border": "#d0d7de",
        "sidebar.foreground": "#1f2328",
        "sidebar.accent.background": "#eaeef2",
        "sidebar.accent.foreground": "#1f2328",
        "sidebar.primary.background": "#0969da",
        "sidebar.primary.foreground": "#ffffff",

        "list.background": "#ffffff",
        "list.head.background": "#f6f8fa",
        "list.even.background": "#fafbfc",
        "list.hover.background": "#f6f8fa",
        "list.active.background": "#ddf4ff",
        "list.active.border": "#0969da",

        "table.background": "#ffffff",
        "table.head.background": "#f6f8fa",
        "table.head.foreground": "#656d76",
        "table.even.background": "#fafbfc",
        "table.hover.background": "#f6f8fa",
        "table.active.background": "#ddf4ff",
        "table.active.border": "#0969da",
        "table.row.border": "#d0d7deb3",

        "selection.background": "#3b82f6",

        "popover.background": "#ffffff",
        "popover.foreground": "#1f2328",
        "caret": "#1f2328",
        "skeleton.background": "#f6f8fa",
        "overlay": "#1f23280d",

        "title_bar.background": "#f6f8fa",
        "title_bar.border": "#d0d7de",
        "status_bar.background": "#f6f8fa",
        "status_bar.border": "#d0d7de",

        "scrollbar.background": "#00000000",
        "scrollbar.thumb.background": "#d0d7de",
        "scrollbar.thumb.hover.background": "#afb8c1",

        "switch.background": "#afb8c1",
        "switch.thumb.background": "#ffffff",

        "window.border": "#d0d7de",
        "drag.border": "#0969da",
        "drop_target.background": "#0969da20"
      },
      "highlight": {
        "editor.background": "#ffffff",
        "editor.foreground": "#1f2328",
        "editor.active_line.background": "#f6f8fa",
        "editor.line_number": "#8c959f",
        "editor.active_line_number": "#1f2328",
        "editor.gutter.background": "#f6f8fa",
        "editor.invisible": "#d0d7de",
        "syntax": {
          "keyword": { "color": "#cf222e" },
          "string": { "color": "#0a3069" },
          "number": { "color": "#0550ae" },
          "constant": { "color": "#0550ae" },
          "boolean": { "color": "#0550ae" },
          "property": { "color": "#0550ae" },
          "function": { "color": "#8250df" },
          "type": { "color": "#953800" },
          "punctuation": { "color": "#57606a" },
          "punctuation.bracket": { "color": "#57606a" },
          "comment": { "color": "#6e7781", "font_style": "italic" }
        }
      }
    },
    {
      "is_default": false,
      "name": "GitHub Dark",
      "mode": "dark",
      "radius": 6,
      "radius.lg": 10,
      "shadow": true,
      "colors": {
        "background": "#0d1117",
        "foreground": "#e6edf3",
        "border": "#30363d",
        "input.border": "#30363d",
        "ring": "#388bfd",
        "link": "#388bfd",
        "link.active": "#58a6ff",
        "link.hover": "#79c0ff",

        "primary.background": "#388bfd",
        "primary.foreground": "#ffffff",
        "primary.hover.background": "#58a6ff",
        "primary.active.background": "#1f6feb",

        "secondary.background": "#21262d",
        "secondary.foreground": "#e6edf3",
        "secondary.hover.background": "#30363d",
        "secondary.active.background": "#388bfd",

        "muted.background": "#161b22",
        "muted.foreground": "#7d8590",

        "accent.background": "#21262d",
        "accent.foreground": "#e6edf3",

        "danger.background": "#f85149",
        "danger.foreground": "#ffffff",
        "danger.hover.background": "#da3633",
        "danger.active.background": "#b62324",

        "success.background": "#3fb950",
        "success.foreground": "#ffffff",
        "success.hover.background": "#2ea043",

        "warning.background": "#d29922",
        "warning.foreground": "#ffffff",
        "warning.hover.background": "#e3b341",

        "info.background": "#388bfd",
        "info.foreground": "#ffffff",

        "sidebar.background": "#010409",
        "sidebar.border": "#21262d",
        "sidebar.foreground": "#e6edf3",
        "sidebar.accent.background": "#161b22",
        "sidebar.accent.foreground": "#e6edf3",
        "sidebar.primary.background": "#388bfd",
        "sidebar.primary.foreground": "#ffffff",

        "list.background": "#0d1117",
        "list.head.background": "#161b22",
        "list.even.background": "#161b2266",
        "list.hover.background": "#161b22",
        "list.active.background": "#1c3450",
        "list.active.border": "#388bfd",

        "table.background": "#0d1117",
        "table.head.background": "#161b22",
        "table.head.foreground": "#7d8590",
        "table.even.background": "#161b2266",
        "table.hover.background": "#161b22",
        "table.active.background": "#1c3450",
        "table.active.border": "#388bfd",
        "table.row.border": "#30363db3",

        "selection.background": "#388bfd",

        "popover.background": "#161b22",
        "popover.foreground": "#e6edf3",
        "caret": "#e6edf3",
        "skeleton.background": "#161b22",
        "overlay": "#00000066",

        "title_bar.background": "#161b22",
        "title_bar.border": "#30363d",
        "status_bar.background": "#161b22",
        "status_bar.border": "#30363d",

        "scrollbar.background": "#00000000",
        "scrollbar.thumb.background": "#30363d",
        "scrollbar.thumb.hover.background": "#484f58",

        "switch.background": "#30363d",
        "switch.thumb.background": "#e6edf3",

        "window.border": "#30363d",
        "drag.border": "#388bfd",
        "drop_target.background": "#388bfd1a"
      },
      "highlight": {
        "editor.background": "#0d1117",
        "editor.foreground": "#e6edf3",
        "editor.active_line.background": "#161b22",
        "editor.line_number": "#6e7681",
        "editor.active_line_number": "#e6edf3",
        "editor.gutter.background": "#010409",
        "editor.invisible": "#30363d",
        "syntax": {
          "keyword": { "color": "#ff7b72" },
          "string": { "color": "#a5d6ff" },
          "number": { "color": "#79c0ff" },
          "constant": { "color": "#79c0ff" },
          "boolean": { "color": "#79c0ff" },
          "property": { "color": "#79c0ff" },
          "function": { "color": "#d2a8ff" },
          "type": { "color": "#ffa657" },
          "punctuation": { "color": "#8b949e" },
          "punctuation.bracket": { "color": "#8b949e" },
          "comment": { "color": "#8b949e", "font_style": "italic" }
        }
      }
    }
  ]
}
"##;

#[cfg(test)]
mod tests {
    use super::AppTheme;
    use gpui_kit::TestAppContext;
    use gpui_kit::component::Theme;

    #[test]
    fn stored_theme_round_trips_all_modes() {
        for mode in [AppTheme::Light, AppTheme::Dark, AppTheme::System] {
            assert_eq!(AppTheme::from_stored(mode.as_stored()), mode);
        }
        assert_eq!(AppTheme::from_stored("unknown"), AppTheme::Light);
    }

    #[gpui_kit::test]
    fn github_themes_define_distinct_editor_backgrounds(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            super::install(cx);
            let theme = Theme::global(cx);
            let light = theme
                .light_theme
                .highlight
                .as_ref()
                .and_then(|highlight| highlight.editor_background)
                .expect("GitHub Light 应定义编辑器底色");
            let dark = theme
                .dark_theme
                .highlight
                .as_ref()
                .and_then(|highlight| highlight.editor_background)
                .expect("GitHub Dark 应定义编辑器底色");
            assert_ne!(light, dark, "亮暗主题的编辑器底色不能相同");
        });
    }
}
