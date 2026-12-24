//! 命令面板：用 GPUI Kit 的 `Command` 搜索并打开组件示例、Toy 工具与 GitHub 仓库。
//!
//! 面板本身是短生命周期的：每次打开时从当前数据生成条目快照，交给 `Command`
//! 负责搜索、分组、虚拟列表与键盘导航。`CommandState` 与对话框一样由本次打开
//! 持有，不在每帧渲染里重建。

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _,
    command::{Command, CommandEntry, CommandGroup, CommandItem, CommandState},
    dialog::DialogEntrance,
    h_flex,
    kbd::Kbd,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;
use ngy_component_gallery::{components as gallery_components, open_example_window};
use ngy_toy_tools::ToyToolsApp;
use ngy_toy_tools::model::ToolId;

use crate::library::Library;

/// 命令确认后要执行的领域动作。
#[derive(Clone, Debug, PartialEq, Eq)]
enum PaletteTarget {
    Example(&'static str),
    Tool(ToolId),
    Repo(String),
}

struct PaletteModel {
    entries: Vec<CommandEntry>,
    /// 与三个分组一一对应：section 0 示例、1 Toy 工具、2 GitHub 仓库。
    targets: Vec<Vec<PaletteTarget>>,
}

fn build_palette(library: &Library) -> PaletteModel {
    let mut example_targets = Vec::new();
    let example_items: Vec<CommandItem> = gallery_components()
        .into_iter()
        .map(|component| {
            example_targets.push(PaletteTarget::Example(component.id()));
            CommandItem::new()
                .label(component.title())
                .icon(component.icon())
                .keywords([
                    "示例",
                    component.id(),
                    component.category(),
                    component.description(),
                ])
        })
        .collect();

    let mut tool_targets = Vec::new();
    let tool_items: Vec<CommandItem> = ToolId::ALL
        .into_iter()
        .map(|tool| {
            tool_targets.push(PaletteTarget::Tool(tool));
            CommandItem::new()
                .label(tool.label())
                .icon(tool.icon())
                .keywords([
                    "toy",
                    "工具",
                    tool.key(),
                    tool.category().label(),
                    tool.description(),
                ])
        })
        .collect();

    let mut repos: Vec<_> = library.repos().to_vec();
    repos.sort_by(|left, right| {
        left.full_name
            .to_lowercase()
            .cmp(&right.full_name.to_lowercase())
            .then_with(|| left.full_name.cmp(&right.full_name))
    });
    let mut repo_targets = Vec::with_capacity(repos.len());
    let repo_items: Vec<CommandItem> = repos
        .into_iter()
        .map(|repo| {
            repo_targets.push(PaletteTarget::Repo(repo.url.clone()));
            let mut keywords = vec!["github".to_string(), repo.url.clone()];
            if let Some(description) = repo.display_description() {
                keywords.push(description.to_string());
            }
            if let Some(language) = &repo.language {
                keywords.push(language.clone());
            }
            keywords.extend(repo.tags.iter().cloned());
            CommandItem::new()
                .label(repo.full_name)
                .icon(IconName::Github)
                .keywords(keywords)
        })
        .collect();

    let entries = vec![
        CommandEntry::Group(
            CommandGroup::new()
                .label("GPUI Kit 示例")
                .items(example_items),
        ),
        CommandEntry::Group(CommandGroup::new().label("Toy 工具").items(tool_items)),
        CommandEntry::Group(CommandGroup::new().label("GitHub 仓库").items(repo_items)),
    ];

    PaletteModel {
        entries,
        targets: vec![example_targets, tool_targets, repo_targets],
    }
}

/// 打开命令面板。选择示例或 Toy 工具会在新窗口打开，GitHub 仓库在浏览器打开。
pub fn open(window: &mut Window, library: Entity<Library>, cx: &mut App) {
    let model = build_palette(library.read(cx));
    let entries = Rc::new(model.entries);
    let targets = Rc::new(model.targets);
    let state = cx.new(|cx| CommandState::new(window, cx));
    let initial_focus = Rc::new(Cell::new(true));
    let state_for_builder = state.clone();

    window.open_dialog(cx, move |dialog, window, cx| {
        // 对话框打开时 Root 会先聚焦外壳；只在首次构建时把焦点交给搜索框，
        // 避免对话框层重建时把焦点从用户正在操作的地方抢走。
        if initial_focus.replace(false) {
            state_for_builder.update(cx, |state, cx| state.focus(window, cx));
        }

        let state = state_for_builder.clone();
        let entries = entries.clone();
        let targets = targets.clone();
        dialog
            .title("命令面板")
            .w(rems(42.).to_pixels(window.rem_size()))
            .entrance(DialogEntrance::None)
            .content(move |content, _, _| {
                let entries = entries.clone();
                let targets = targets.clone();
                let mut command = Command::new(&state)
                    .large()
                    .bordered(false)
                    .w_full()
                    .placeholder("搜索组件示例、Toy 工具或 GitHub 仓库…")
                    .aria_label("搜索命令")
                    .highlight_matches(true)
                    .max_h(rems(24.))
                    .empty(|_, _, cx| {
                        let muted = cx.theme().muted_foreground;
                        v_flex()
                            .items_center()
                            .gap_2()
                            .py_4()
                            .child(Icon::new(IconName::Search).size_8().text_color(muted))
                            .child(div().text_sm().child("没有匹配的命令"))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child("试试组件名、工具名或 GitHub 仓库名"),
                            )
                    })
                    .footer(|_, _, cx| {
                        let theme = cx.theme();
                        v_flex()
                            .w_full()
                            .gap_1()
                            .px_3()
                            .py_2()
                            .border_t_1()
                            .border_color(theme.border)
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(Kbd::label("↑↓"))
                                    .child("选择")
                                    .child(Kbd::label("Enter"))
                                    .child("打开")
                                    .child(Kbd::label("Esc"))
                                    .child("关闭"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child("示例与 Toy 工具在新窗口打开，GitHub 仓库在浏览器打开"),
                            )
                    })
                    .on_confirm(move |index, window, cx| {
                        let Some(target) = targets
                            .get(index.section)
                            .and_then(|section| section.get(index.row))
                            .cloned()
                        else {
                            return;
                        };
                        window.close_dialog(cx);
                        match target {
                            PaletteTarget::Example(id) => {
                                let _ = open_example_window(id, cx);
                            }
                            PaletteTarget::Tool(tool) => {
                                ToyToolsApp::open_tool_window(tool, cx);
                            }
                            PaletteTarget::Repo(url) => cx.open_url(&url),
                        }
                    });
                for entry in entries.iter().cloned() {
                    command = match entry {
                        CommandEntry::Item(item) => command.item(item),
                        CommandEntry::Group(group) => command.group(group),
                        CommandEntry::Separator => command.separator(),
                    };
                }
                content.child(command)
            })
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repos::Repo;
    use core::prelude::v1::test;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn library_with_repo() -> (Library, std::path::PathBuf) {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "ngy-command-palette-{}-{stamp}",
            std::process::id()
        ));
        let mut library = Library::load_from(dir.join("library.db"));
        library.add_repo(Repo::new("owner/alpha".to_string(), None, 1));
        (library, dir)
    }

    #[test]
    fn palette_includes_every_example_tool_and_repo() {
        let (library, dir) = library_with_repo();
        let model = build_palette(&library);

        assert_eq!(model.entries.len(), 3, "固定三个分组，IndexPath 映射才稳定");
        assert_eq!(model.targets.len(), 3);
        assert_eq!(model.targets[0].len(), 81, "全部组件示例都可搜索");
        assert_eq!(model.targets[1].len(), 13, "全部 Toy 工具都可搜索");
        assert_eq!(
            model.targets[2],
            vec![PaletteTarget::Repo(
                "https://github.com/owner/alpha".to_string()
            )]
        );
        assert!(matches!(
            model.targets[0].first(),
            Some(PaletteTarget::Example("accordion"))
        ));
        assert_eq!(
            model.targets[1].first(),
            Some(&PaletteTarget::Tool(ToolId::Timestamp))
        );

        std::fs::remove_dir_all(&dir).ok();
    }
}
