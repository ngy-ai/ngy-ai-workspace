//! GPUI Kit 组件示例库。
//!
//! 收拢原 `rust-study` 的 81 个组件示例：按分类浏览组件目录，点击卡片在工作台
//! 页面内查看对应示例，也可以从示例标题栏把当前示例单独放到新窗口中打开。
//! 示例统一使用工作台的全局主题，不再自带主题切换。

extern crate gpui_kit as gpui;

mod catalog;
mod components;
mod example;
mod gallery;
#[cfg(test)]
mod verify;

use gpui_kit::App;
use gpui_kit::assets::IconName;

use crate::catalog::COMPONENTS;

pub use gallery::ComponentGallery;

/// 组件目录里可供命令面板等外层入口读取的只读条目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GalleryComponent {
    id: &'static str,
    title: &'static str,
    description: &'static str,
    icon: IconName,
    category: &'static str,
}

impl GalleryComponent {
    pub fn id(&self) -> &'static str {
        self.id
    }

    pub fn title(&self) -> &'static str {
        self.title
    }

    pub fn description(&self) -> &'static str {
        self.description
    }

    pub fn icon(&self) -> IconName {
        self.icon
    }

    pub fn category(&self) -> &'static str {
        self.category
    }
}

/// 返回全部组件示例的目录快照。
pub fn components() -> Vec<GalleryComponent> {
    COMPONENTS
        .iter()
        .map(|component| GalleryComponent {
            id: component.id,
            title: component.title,
            description: component.description,
            icon: component.icon,
            category: component.category,
        })
        .collect()
}

/// 按稳定 id 在独立窗口中打开组件示例。找不到 id 时返回 `false`。
pub fn open_example_window(id: &str, cx: &mut App) -> bool {
    let Some(component) = COMPONENTS
        .iter()
        .copied()
        .find(|component| component.id == id)
    else {
        return false;
    };
    gallery::open_example_window(component, cx);
    true
}

/// 为单个组件生成无头渲染校验测试。
#[macro_export]
macro_rules! component_test {
    ($id:expr) => {
        #[cfg(test)]
        mod tests {
            #[gpui_kit::test]
            async fn renders(cx: &mut gpui_kit::TestAppContext) {
                $crate::verify::verify_component($id, cx).await;
            }
        }
    };
}

/// 为依赖尺寸测量的组件生成注册校验测试（无头渲染会触发测量循环）。
#[macro_export]
macro_rules! component_test_registration {
    ($id:expr) => {
        #[cfg(test)]
        mod tests {
            #[test]
            fn registered() {
                $crate::verify::verify_component_registration($id);
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_exposes_every_component_with_a_unique_stable_id() {
        let components = components();
        assert_eq!(components.len(), 81);

        let mut ids = HashSet::new();
        for component in &components {
            assert!(
                ids.insert(component.id()),
                "组件 id 重复：{}",
                component.id()
            );
            assert!(!component.title().is_empty());
            assert!(!component.description().is_empty());
            assert!(!component.category().is_empty());
        }
        assert!(
            components
                .iter()
                .any(|component| component.id() == "command")
        );
    }
}
