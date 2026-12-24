//! S3 同步状态的界面侧观察者。
//!
//! [`StorageManager`](crate::s3::sync::StorageManager) 在后台线程里推进同步，
//! 设置页和状态栏需要在不阻塞主线程的前提下看到最新状态。这个实体按很短的
//! 周期读取管理器快照，只有状态真的变化时才通知视图重绘；设置页在发起启用 /
//! 切回操作时也会直接写入当前操作说明，让状态栏立刻出现「同步中」。

use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::s3::sync::{Mode, SyncStatus};

/// 同步状态轮询周期。后台同步线程本身每 10 秒跑一轮，这里只需要足够快地
/// 捕捉 `syncing` 开关和错误变化。
const POLL_INTERVAL: Duration = Duration::from_millis(300);

pub struct S3UiState {
    status: SyncStatus,
    /// 当前正在执行的切换/检查操作说明；非空时状态栏立即给出反馈。
    operation: Option<String>,
    /// 是否在状态栏显示同步按钮。首次启用远程或切回内嵌后一直保留。
    visible: bool,
    _ticker: Task<()>,
}

impl S3UiState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let status = crate::s3::status();
        let visible = status_is_visible(&status);
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_INTERVAL).await;
                let alive = this.update(cx, |state, cx| state.refresh(cx)).is_ok();
                if !alive {
                    break;
                }
            }
        });
        Self {
            status,
            operation: None,
            visible,
            _ticker: ticker,
        }
    }

    pub fn status(&self) -> &SyncStatus {
        &self.status
    }

    pub fn operation(&self) -> Option<&str> {
        self.operation.as_deref()
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn is_syncing(&self) -> bool {
        self.status.syncing
    }

    pub fn is_busy(&self) -> bool {
        self.operation.is_some()
    }

    /// 设置页开始一次启用远程 / 切回内嵌操作时调用。
    pub fn begin_operation(&mut self, label: impl Into<String>, cx: &mut Context<Self>) {
        self.operation = Some(label.into());
        self.visible = true;
        self.refresh(cx);
        cx.notify();
    }

    /// 设置页完成一次操作（无论成功失败）后调用。
    pub fn finish_operation(&mut self, cx: &mut Context<Self>) {
        self.operation = None;
        self.refresh(cx);
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let status = crate::s3::status();
        let visible = self.visible || status_is_visible(&status);
        if self.status != status || self.visible != visible {
            self.status = status;
            self.visible = visible;
            cx.notify();
        }
    }
}

fn status_is_visible(status: &SyncStatus) -> bool {
    status.mode == Mode::Remote
        || status.syncing
        || status.last_sync.is_some()
        || status.last_error.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn begin_operation_reveals_the_status_bar_button(cx: &mut TestAppContext) {
        let state = cx.update(|cx| cx.new(S3UiState::new));
        assert!(
            !state.read_with(cx, |state, _| state.visible()),
            "默认内嵌模式且尚未操作时不显示同步按钮"
        );

        cx.update(|cx| {
            state.update(cx, |state, cx| {
                state.begin_operation("正在启用远程 S3…", cx);
            });
        });
        state.read_with(cx, |state, _| {
            assert!(state.visible(), "开始操作后应显示同步按钮");
            assert!(state.is_busy(), "操作期间应标记为忙碌");
            assert_eq!(state.operation(), Some("正在启用远程 S3…"));
        });

        cx.update(|cx| {
            state.update(cx, |state, cx| state.finish_operation(cx));
        });
        state.read_with(cx, |state, _| {
            assert!(state.visible(), "操作结束后按钮保留，供继续查看明细");
            assert!(!state.is_busy());
        });
    }
}
