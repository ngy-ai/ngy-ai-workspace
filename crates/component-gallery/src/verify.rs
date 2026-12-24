//! 组件示例的无头渲染校验。
//!
//! 每个组件文件通过 [`component_test!`] 宏调用本模块，
//! 在真实 GPUI 窗口中渲染该组件示例并断言根节点可见。

use std::time::Duration;

use crate::catalog::COMPONENTS;
use crate::example::ComponentExample;
use gpui_kit::base::IndexPath;
use gpui_kit::component::select::SelectEvent;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AppContext, Bounds, SharedString, TestAppContext, WindowBounds, WindowOptions, point, px, size,
};

/// 轻量校验：仅验证组件已注册到 catalog。
///
/// 用于依赖虚拟列表/尺寸测量的组件（carousel/diff/dock），
/// 这些组件在无头窗口的 `render_frame` 会触发测量循环，
/// 因此改为验证注册完整性，运行时仍由真实窗口渲染。
pub(crate) fn verify_component_registration(id: &'static str) {
    let component = COMPONENTS.iter().find(|component| component.id == id);
    assert!(
        component.is_some(),
        "组件 {id} 未注册到 catalog，请检查 catalog.rs"
    );
}

async fn open_accordion_example(
    cx: &mut TestAppContext,
) -> (
    gpui_kit::AnyWindowHandle,
    gpui_kit::Entity<ComponentExample>,
) {
    cx.update(gpui_kit::init);
    let component: &'static crate::catalog::ComponentInfo = COMPONENTS
        .iter()
        .find(|component| component.id == "accordion")
        .unwrap();

    cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(880.), px(720.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| ComponentExample::new(*component, window, cx)),
        )
    })
    .await
    .unwrap()
}

/// 交互校验：点击 Accordion 第二个面板，验证展开状态随点击更新。
pub(crate) async fn verify_accordion_toggle(cx: &mut TestAppContext) {
    let (handle, entity) = open_accordion_example(cx).await;

    let initial = cx.update(|cx| entity.read(cx).accordion_open.clone());
    assert_eq!(initial, vec![0], "初始应展开第一项");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(("trigger", 1usize), cx);
    })
    .unwrap();

    let opened = cx.update(|cx| entity.read(cx).accordion_open.clone());
    assert!(
        opened.contains(&1),
        "点击第二项后应展开该项，实际展开项：{opened:?}"
    );
}

/// 交互校验：顶部配置项应改变 Accordion 的展开规则与可用状态。
pub(crate) async fn verify_accordion_config(cx: &mut TestAppContext) {
    let (handle, entity) = open_accordion_example(cx).await;

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert_eq!(window.find("accordion-multiple").checked(), Some(true));
        assert_eq!(window.find("accordion-bordered").checked(), Some(true));
        assert_eq!(window.find("accordion-disabled").checked(), Some(false));

        let medium_height = window
            .within("example-accordion")
            .find(("trigger", 0usize))
            .bounds()
            .size
            .height;
        window.find("accordion-size-select");
        let size_state = entity.read(cx).accordion_size.clone();
        size_state.update(cx, |state, cx| {
            state.set_selected_index(Some(IndexPath::new(3)), window, cx);
        });
        entity.update(cx, |_, cx| cx.notify());
        window.render_frame(cx);

        assert_eq!(
            size_state.read(cx).selected_value(),
            Some(&"Large"),
            "尺寸选择应更新状态"
        );
        let large_height = window
            .within("example-accordion")
            .find(("trigger", 0usize))
            .bounds()
            .size
            .height;
        assert!(
            large_height > medium_height,
            "Large 尺寸应增大标题高度，实际 {medium_height:?} -> {large_height:?}"
        );

        window
            .within("example-accordion")
            .click(("trigger", 1usize), cx);
        window
            .within("example-accordion")
            .click(("trigger", 2usize), cx);
        assert_eq!(
            entity.read(cx).accordion_open,
            vec![0, 1, 2],
            "multiple 开启时应能同时展开多项"
        );

        window.click("accordion-multiple", cx);
        assert_eq!(window.find("accordion-multiple").checked(), Some(false));
        window
            .within("example-accordion")
            .click(("trigger", 0usize), cx);
        window
            .within("example-accordion")
            .click(("trigger", 0usize), cx);
        assert_eq!(
            entity.read(cx).accordion_open,
            vec![0],
            "multiple 关闭时应只保留最后点击的一项"
        );

        window.click("accordion-bordered", cx);
        assert_eq!(window.find("accordion-bordered").checked(), Some(false));

        window.click("accordion-disabled", cx);
        assert_eq!(window.find("accordion-disabled").checked(), Some(true));
        assert_eq!(
            window
                .within("example-accordion")
                .find(("trigger", 0usize))
                .disabled(),
            Some(true),
            "禁用配置应作用于 Accordion 标题"
        );

        assert!(
            entity
                .read(cx)
                .last_action
                .as_deref()
                .is_some_and(|action| action.contains("禁用")),
            "配置变化应写入事件调试信息"
        );

        size_state.update(cx, |_, cx| {
            cx.emit(SelectEvent::<Vec<&'static str>>::Confirm(Some("Large")));
        });
    })
    .unwrap();

    let action = cx.update(|cx| entity.read(cx).last_action.clone());
    assert!(
        action
            .as_deref()
            .is_some_and(|action| action.contains("尺寸：Large")),
        "尺寸变化应写入事件调试信息，实际：{action:?}"
    );
}

/// 交互校验：展开父面板后，点击嵌套子面板应改变其展开状态。
pub(crate) async fn verify_nested_accordion_toggle(cx: &mut TestAppContext) {
    let (handle, entity) = open_accordion_example(cx).await;

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(("trigger", 3usize), cx);
    })
    .unwrap();

    // 展开动画期间面板内容会被裁剪，先推进测试时钟让 reveal 落定。
    cx.executor().advance_clock(Duration::from_millis(1000));
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();

    cx.update_window(handle, |_, window, cx| {
        assert_eq!(
            window
                .within("example-nested-accordion")
                .find(("trigger", 0usize))
                .expanded(),
            Some(false),
            "嵌套子面板初始应为收起状态"
        );

        window
            .within("example-nested-accordion")
            .click(("trigger", 0usize), cx);
        assert_eq!(
            entity.read(cx).nested_accordion_open,
            vec![0],
            "点击后应记录嵌套展开项"
        );
        assert_eq!(
            entity.read(cx).last_action.as_deref(),
            Some("嵌套展开项：[0]"),
            "点击后应记录嵌套展开调试信息"
        );
        assert_eq!(
            window
                .within("example-nested-accordion")
                .find(("trigger", 0usize))
                .expanded(),
            Some(true),
            "点击嵌套子标题后应展开该项"
        );
    })
    .unwrap();
}

async fn open_color_picker_example(
    cx: &mut TestAppContext,
) -> (
    gpui_kit::AnyWindowHandle,
    gpui_kit::Entity<ComponentExample>,
) {
    cx.update(gpui_kit::init);
    let component: &'static crate::catalog::ComponentInfo = COMPONENTS
        .iter()
        .find(|component| component.id == "color-picker")
        .unwrap();

    cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1200.), px(820.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| ComponentExample::new(*component, window, cx)),
        )
    })
    .await
    .unwrap()
}

/// 交互校验：点击 ColorPicker 触发器后弹层出现，且父视图重绘不会重置状态。
fn color_picker_is_open(
    cx: &mut TestAppContext,
    entity: &gpui_kit::Entity<ComponentExample>,
) -> bool {
    cx.update(|cx| {
        entity
            .read(cx)
            .color_picker_state
            .as_ref()
            .expect("color picker state")
            .read(cx)
            .is_open()
    })
}

pub(crate) async fn verify_color_picker_click(cx: &mut TestAppContext) {
    let (handle, entity) = open_color_picker_example(cx).await;

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    assert!(
        !color_picker_is_open(cx, &entity),
        "ColorPicker 初始应为关闭状态"
    );

    cx.update_window(handle, |_, window, cx| {
        window.click_at("example-color-picker", point(px(20.), px(16.)), cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert!(
        color_picker_is_open(cx, &entity),
        "点击触发器后应打开颜色选择器"
    );

    cx.update(|cx| entity.update(cx, |_, cx| cx.notify()));
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    assert!(
        color_picker_is_open(cx, &entity),
        "父视图重绘后状态应保持打开，不能被重建的状态重置"
    );
}

pub(crate) async fn verify_component(id: &'static str, cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let component: &'static crate::catalog::ComponentInfo = COMPONENTS
        .iter()
        .find(|component| component.id == id)
        .unwrap_or_else(|| panic!("组件 {id} 未注册到 catalog"));

    let (handle, _) = cx
        .update(|cx| {
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                        Default::default(),
                        size(px(880.), px(720.)),
                    ))),
                    ..Default::default()
                },
                cx,
                |window, cx| cx.new(|cx| ComponentExample::new(*component, window, cx)),
            )
        })
        .await
        .unwrap_or_else(|_| panic!("组件 {id} 无法打开校验窗口"));

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let roots = window.find_all("example-root");
        let root = roots
            .first()
            .unwrap_or_else(|| panic!("组件 {id} 的示例根节点未渲染，请检查示例实现"));
        assert!(
            root.visible(),
            "组件 {id} 的示例根节点不可见，请检查示例实现"
        );
        debug_assert!(
            root.bounds().size.width > px(0.),
            "组件 {id} 的示例根节点宽度为零"
        );
    })
    .unwrap_or_else(|_| panic!("组件 {id} 的校验窗口无法更新"));
}

async fn open_alert_dialog_example(
    cx: &mut TestAppContext,
) -> (
    gpui_kit::AnyWindowHandle,
    gpui_kit::Entity<ComponentExample>,
) {
    cx.update(gpui_kit::init);
    let component: &'static crate::catalog::ComponentInfo = COMPONENTS
        .iter()
        .find(|component| component.id == "alert-dialog")
        .unwrap();

    cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1200.), px(820.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| ComponentExample::new(*component, window, cx)),
        )
    })
    .await
    .unwrap()
}

/// 交互校验：顶部配置项应改变 AlertDialog 的呈现规则与调试信息。
pub(crate) async fn verify_alert_dialog_config(cx: &mut TestAppContext) {
    let (handle, entity) = open_alert_dialog_example(cx).await;

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert_eq!(
            window.find("alert-dialog-overlay-closable").checked(),
            Some(false)
        );
        assert_eq!(
            window.find("alert-dialog-close-button").checked(),
            Some(false)
        );
        assert_eq!(window.find("alert-dialog-keyboard").checked(), Some(true));
        assert_eq!(window.find("alert-dialog-show-icon").checked(), Some(false));
        assert_eq!(window.find("alert-dialog-centered").checked(), Some(false));
        assert_eq!(
            window.find("alert-dialog-show-cancel").checked(),
            Some(true)
        );
        assert_eq!(window.find("alert-dialog-danger").checked(), Some(false));
        window.find("alert-dialog-entrance-select");
        window.find("alert-dialog-width-select");

        window.click("alert-dialog-overlay-closable", cx);
        assert_eq!(
            window.find("alert-dialog-overlay-closable").checked(),
            Some(true)
        );
        assert!(entity.read(cx).alert_dialog_overlay_closable);
        assert!(
            entity
                .read(cx)
                .last_action
                .as_deref()
                .is_some_and(|action| action.contains("overlay_closable")),
            "遮罩关闭配置应写入调试信息"
        );

        window.click("alert-dialog-close-button", cx);
        assert!(entity.read(cx).alert_dialog_close_button);
        window.click("alert-dialog-keyboard", cx);
        assert!(!entity.read(cx).alert_dialog_keyboard);
        window.click("alert-dialog-show-icon", cx);
        assert!(entity.read(cx).alert_dialog_show_icon);
        window.click("alert-dialog-centered", cx);
        assert!(entity.read(cx).alert_dialog_centered);
        window.click("alert-dialog-show-cancel", cx);
        assert!(!entity.read(cx).alert_dialog_show_cancel);
        window.click("alert-dialog-danger", cx);
        assert!(entity.read(cx).alert_dialog_danger);

        let entrance_state = entity.read(cx).alert_dialog_entrance.clone();
        let width_state = entity.read(cx).alert_dialog_width.clone();
        assert_eq!(
            entrance_state.read(cx).selected_value(),
            Some(&"SlideDown"),
            "入场动画默认应为 SlideDown"
        );
        assert_eq!(
            width_state.read(cx).selected_value(),
            Some(&"448"),
            "宽度默认应为 448"
        );

        entrance_state.update(cx, |state, cx| {
            state.set_selected_index(Some(IndexPath::new(1)), window, cx);
        });
        width_state.update(cx, |state, cx| {
            state.set_selected_index(Some(IndexPath::new(2)), window, cx);
        });
        entity.update(cx, |_, cx| cx.notify());
        window.render_frame(cx);

        assert_eq!(entrance_state.read(cx).selected_value(), Some(&"Fade"));
        assert_eq!(width_state.read(cx).selected_value(), Some(&"640"));

        entrance_state.update(cx, |_, cx| {
            cx.emit(SelectEvent::<Vec<&'static str>>::Confirm(Some("Fade")));
        });
        width_state.update(cx, |_, cx| {
            cx.emit(SelectEvent::<Vec<&'static str>>::Confirm(Some("640")));
        });
    })
    .unwrap();

    let action = cx.update(|cx| entity.read(cx).last_action.clone());
    assert!(
        action
            .as_deref()
            .is_some_and(|action| action.contains("宽度：640")),
        "宽度变化应写入调试信息，实际：{action:?}"
    );
}

/// 通用交互校验：顶部布尔开关与枚举切换应改变选项状态并写入调试信息。
pub(crate) async fn verify_example_options(
    id: &'static str,
    flags: &'static [(&'static str, bool)],
    choices: &'static [(&'static str, &'static [&'static str], usize)],
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let component: &'static crate::catalog::ComponentInfo = COMPONENTS
        .iter()
        .find(|component| component.id == id)
        .unwrap_or_else(|| panic!("组件 {id} 未注册到 catalog"));

    let (handle, entity) = cx
        .update(|cx| {
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                        Default::default(),
                        size(px(1200.), px(820.)),
                    ))),
                    ..Default::default()
                },
                cx,
                |window, cx| cx.new(|cx| ComponentExample::new(*component, window, cx)),
            )
        })
        .await
        .unwrap_or_else(|_| panic!("组件 {id} 无法打开校验窗口"));

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        for &(flag_id, default) in flags {
            assert_eq!(
                window.find(flag_id).checked(),
                Some(default),
                "{id} 的 {flag_id} 初始值不符合预期"
            );
        }
        for &(choice_id, values, default) in choices {
            for index in 0..values.len() {
                window.find(SharedString::from(format!("{choice_id}-{index}")));
            }
            assert!(default < values.len(), "{choice_id} 的默认下标越界");
        }

        for &(flag_id, default) in flags {
            window.click(flag_id, cx);
            assert_eq!(
                window.find(flag_id).checked(),
                Some(!default),
                "{flag_id} 点击后应切换"
            );
            assert_eq!(
                entity.read(cx).options.flag(flag_id, default),
                !default,
                "{flag_id} 应写入选项状态"
            );
            assert!(
                entity
                    .read(cx)
                    .last_action
                    .as_deref()
                    .is_some_and(|action| action.contains(flag_id)),
                "{flag_id} 应写入调试信息"
            );
        }

        for &(choice_id, values, default) in choices {
            if values.len() < 2 {
                continue;
            }
            let next = (default + 1) % values.len();
            window.click(SharedString::from(format!("{choice_id}-{next}")), cx);
            assert_eq!(
                entity.read(cx).options.choice(choice_id, default),
                next,
                "{choice_id} 应写入选项状态"
            );
            assert!(
                entity
                    .read(cx)
                    .last_action
                    .as_deref()
                    .is_some_and(|action| action.contains(values[next])),
                "{choice_id} 应写入调试信息"
            );
        }
    })
    .unwrap_or_else(|_| panic!("组件 {id} 的校验窗口无法更新"));
}
