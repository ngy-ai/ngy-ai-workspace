//! 中央区页签：有哪些页、页头文案与结构树是否出现。
//!
//! 具体视图在各自模块里渲染，由 `MinActionApp` 按当前页签分发；这里只保留与页签
//! 本身有关的定义，避免根视图继续变长。

/// 中央区页签。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoTab {
    /// 任务管理：建任务、调频率与进度。
    Tasks,
    /// 待办：上搜索筛选，下左列表右备注。
    Todos,
    /// 复习统计：窗口分项、连续达成与任务进度。
    Stats,
}

impl TodoTab {
    /// 页签展示文案。
    pub fn label(self) -> &'static str {
        match self {
            TodoTab::Tasks => "任务",
            TodoTab::Todos => "待办",
            TodoTab::Stats => "统计",
        }
    }

    /// 页头标题与一句说明。
    pub(crate) fn heading(self) -> (&'static str, &'static str) {
        match self {
            TodoTab::Tasks => ("任务", "按结构树筛选任务，点击卡片即可编辑内容。"),
            TodoTab::Todos => ("待办", "上搜索筛选，下列表右备注。"),
            TodoTab::Stats => ("统计", "看看最近 30 天的完成情况与复习进度。"),
        }
    }

    /// 是否显示左侧结构树：只有任务页需要按结构挑选任务。
    pub(crate) fn shows_structure(self) -> bool {
        self == TodoTab::Tasks
    }
}
