//! 工具箱根视图：工具目录、分类筛选与具体工具页的路由。
//!
//! 所有工具视图在创建后一直保留，切回目录或切换工具不会丢掉已输入的内容。
//! 主题与窗口由外层工作台管理，这里只使用全局主题令牌。

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::home::HomeView;
use crate::model::{Category, ToolId};
use crate::pages::{
    EncodingKind, EncodingView, HashKind, HashView, HmacView, JsonView, TimestampView, UnicodeView,
    UrlView, UuidView,
};
use crate::ui::{Chrome, toggle_button, watch_theme};

/// 首页筛选与当前打开的工具栏状态。
pub(crate) struct ToolboxState {
    category: Category,
    active_tool: Option<ToolId>,
}

impl ToolboxState {
    fn new() -> Self {
        Self {
            category: Category::All,
            active_tool: None,
        }
    }

    fn with_tool(tool: ToolId) -> Self {
        Self {
            category: Category::All,
            active_tool: Some(tool),
        }
    }

    pub(crate) fn category(&self) -> Category {
        self.category
    }

    pub(crate) fn active_tool(&self) -> Option<ToolId> {
        self.active_tool
    }

    pub(crate) fn select_category(&mut self, category: Category, cx: &mut Context<Self>) {
        if self.category != category {
            self.category = category;
            cx.notify();
        }
    }

    pub(crate) fn open_tool(&mut self, tool: ToolId, cx: &mut Context<Self>) {
        if self.active_tool != Some(tool) {
            self.active_tool = Some(tool);
            cx.notify();
        }
    }

    pub(crate) fn back_home(&mut self, cx: &mut Context<Self>) {
        if self.active_tool.take().is_some() {
            cx.notify();
        }
    }
}

/// 合并后的开发工具箱根视图。
pub struct ToyToolsApp {
    state: Entity<ToolboxState>,
    home: Entity<HomeView>,
    timestamp: Entity<TimestampView>,
    json: Entity<JsonView>,
    unicode: Entity<UnicodeView>,
    uuid: Entity<UuidView>,
    md5: Entity<HashView>,
    sha1: Entity<HashView>,
    sha256: Entity<HashView>,
    sha512: Entity<HashView>,
    hmac: Entity<HmacView>,
    crc32: Entity<HashView>,
    base64: Entity<EncodingView>,
    url: Entity<UrlView>,
    hex: Entity<EncodingView>,
    /// 独立工具窗口：没有工具目录可返回，也不再显示「在新窗口打开」。
    standalone: bool,
    _subscriptions: Vec<Subscription>,
}

impl ToyToolsApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::build(None, window, cx)
    }

    /// 创建只承载一个工具的独立窗口内容。
    pub fn new_detached(tool: ToolId, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::build(Some(tool), window, cx)
    }

    fn build(tool: Option<ToolId>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = cx.new(|_| match tool {
            Some(tool) => ToolboxState::with_tool(tool),
            None => ToolboxState::new(),
        });
        let home = cx.new(|cx| HomeView::new(state.clone(), cx));
        let timestamp = cx.new(|cx| TimestampView::new(window, cx));
        let json = cx.new(|cx| JsonView::new(window, cx));
        let unicode = cx.new(|cx| UnicodeView::new(window, cx));
        let uuid = cx.new(|cx| UuidView::new(window, cx));
        let md5 = cx.new(|cx| HashView::new(HashKind::Md5, window, cx));
        let sha1 = cx.new(|cx| HashView::new(HashKind::Sha1, window, cx));
        let sha256 = cx.new(|cx| HashView::new(HashKind::Sha256, window, cx));
        let sha512 = cx.new(|cx| HashView::new(HashKind::Sha512, window, cx));
        let hmac = cx.new(|cx| HmacView::new(window, cx));
        let crc32 = cx.new(|cx| HashView::new(HashKind::Crc32, window, cx));
        let base64 = cx.new(|cx| EncodingView::new(EncodingKind::Base64, window, cx));
        let url = cx.new(|cx| UrlView::new(window, cx));
        let hex = cx.new(|cx| EncodingView::new(EncodingKind::Hex, window, cx));
        let subscription = cx.observe(&state, |_, _, cx| cx.notify());
        watch_theme(cx);

        Self {
            state,
            home,
            timestamp,
            json,
            unicode,
            uuid,
            md5,
            sha1,
            sha256,
            sha512,
            hmac,
            crc32,
            base64,
            url,
            hex,
            standalone: tool.is_some(),
            _subscriptions: vec![subscription],
        }
    }

    /// 在独立窗口中打开指定工具。新窗口使用自己的输入状态，不影响当前窗口。
    pub fn open_tool_window(tool: ToolId, cx: &mut App) {
        let bounds = Bounds::centered(None, size(px(920.), px(640.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(640.), px(480.))),
            titlebar: Some(TitlebarOptions {
                title: Some(format!("{} — Ngy 工作台", tool.label()).into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| ToyToolsApp::new_detached(tool, window, cx))
        })
        .detach_and_log_err(cx);
    }

    fn visible_count(category: Category) -> usize {
        ToolId::ALL
            .into_iter()
            .filter(|tool| category == Category::All || tool.category() == category)
            .count()
    }

    fn render_home_toolbar(&self, category: Category, chrome: &Chrome) -> AnyElement {
        let category_buttons =
            h_flex()
                .gap_1()
                .items_center()
                .children(Category::FILTERS.into_iter().map(|item| {
                    let state = self.state.clone();
                    toggle_button(
                        SharedString::from(format!("toolbox-category-{}", item.key())),
                        item.label(),
                        item == category,
                        move |_, _, cx| {
                            state.update(cx, |state, cx| state.select_category(item, cx));
                        },
                    )
                }));

        h_flex()
            .id("toolbox-toolbar")
            .test_support()
            .flex_none()
            .w_full()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(chrome.border)
            .bg(chrome.title_bar)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Icon::new(IconName::Wrench).size_4())
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("工具目录"),
                    ),
            )
            .child(div().w(px(1.)).h_4().flex_shrink_0().bg(chrome.border))
            .child(category_buttons)
            .child(div().flex_1())
            .child(
                div()
                    .text_xs()
                    .text_color(chrome.muted_foreground)
                    .child(format!("{} 个工具", Self::visible_count(category))),
            )
            .into_any_element()
    }

    fn render_tool_toolbar(
        &self,
        tool: ToolId,
        chrome: &Chrome,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let back = Button::new("toolbox-back")
            .ghost()
            .xsmall()
            .h_6()
            .px_3()
            .icon(IconName::ArrowLeft)
            .label("工具列表")
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.update(cx, |state, cx| state.back_home(cx));
            }));
        let open_in_window = Button::new("toolbox-open-window")
            .ghost()
            .small()
            .icon(IconName::ExternalLink)
            .tooltip("在新窗口打开")
            .on_click(move |_, _, cx| {
                ToyToolsApp::open_tool_window(tool, cx);
            });

        h_flex()
            .id("toolbox-toolbar")
            .test_support()
            .flex_none()
            .w_full()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(chrome.border)
            .bg(chrome.title_bar)
            .when(!self.standalone, |this| {
                this.child(back)
                    .child(div().w(px(1.)).h_4().flex_shrink_0().bg(chrome.border))
            })
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .child(Icon::new(tool.icon()).size_4())
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .flex_shrink_0()
                            .child(tool.label()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(chrome.muted_foreground)
                            .child(tool.description()),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(chrome.muted_foreground)
                    .child("本地处理"),
            )
            .when(!self.standalone, |this| this.child(open_in_window))
            .into_any_element()
    }

    fn render_content(&self, active: Option<ToolId>) -> AnyElement {
        match active {
            None => self.home.clone().into_any_element(),
            Some(ToolId::Timestamp) => self.timestamp.clone().into_any_element(),
            Some(ToolId::Json) => self.json.clone().into_any_element(),
            Some(ToolId::Unicode) => self.unicode.clone().into_any_element(),
            Some(ToolId::Uuid) => self.uuid.clone().into_any_element(),
            Some(ToolId::Md5) => self.md5.clone().into_any_element(),
            Some(ToolId::Sha1) => self.sha1.clone().into_any_element(),
            Some(ToolId::Sha256) => self.sha256.clone().into_any_element(),
            Some(ToolId::Sha512) => self.sha512.clone().into_any_element(),
            Some(ToolId::Hmac) => self.hmac.clone().into_any_element(),
            Some(ToolId::Crc32) => self.crc32.clone().into_any_element(),
            Some(ToolId::Base64) => self.base64.clone().into_any_element(),
            Some(ToolId::Url) => self.url.clone().into_any_element(),
            Some(ToolId::Hex) => self.hex.clone().into_any_element(),
        }
    }
}

impl Render for ToyToolsApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = Chrome::of(cx);
        let (category, active) = {
            let state = self.state.read(cx);
            (state.category(), state.active_tool())
        };
        let toolbar = match active {
            Some(tool) => self.render_tool_toolbar(tool, &chrome, cx),
            None => self.render_home_toolbar(category, &chrome),
        };
        let content = self.render_content(active);
        let scroll_id = match active {
            Some(tool) => format!("toolbox-scroll-{}", tool.key()),
            None => format!("toolbox-scroll-{}", category.key()),
        };
        let scroll = div()
            .id(SharedString::from(scroll_id))
            .size_full()
            .overflow_y_scrollbar()
            .child(content);

        v_flex()
            .id("toolbox-root")
            .test_support()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(chrome.background)
            .text_color(chrome.foreground)
            .child(toolbar)
            .child(
                div()
                    .id("toolbox-content")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .child(scroll),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use gpui_kit::TestAppContext;
    use gpui_kit::component::Root;
    use gpui_kit::test::{TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Harness {
        root: Entity<Root>,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.root.clone()
        }
    }

    fn click_label(window: &mut Window, cx: &mut App, label: &str) {
        let target = window.find_by_label(label);
        let bounds = target.bounds();
        let click = point(
            bounds.origin.x + bounds.size.width / 2.,
            bounds.origin.y + bounds.size.height / 2.,
        );
        window.pointer_down(click, MouseButton::Left, cx);
        window.pointer_up(click, MouseButton::Left, cx);
        window.render_frame(cx);
    }

    #[gpui_kit::test]
    fn catalog_filters_and_opens_a_tool(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let slot = Rc::new(RefCell::new(None));
        let slot_for_window = slot.clone();
        let handle = cx.add_window(move |window, cx| {
            let app = cx.new(|cx| ToyToolsApp::new(window, cx));
            *slot_for_window.borrow_mut() = Some(app.clone());
            let root = cx.new(|cx| Root::new(app, window, cx));
            Harness { root }
        });

        cx.update_window(handle.into(), |_, window, cx| {
            let app = slot.borrow().clone().expect("工具箱已创建");
            window.render_frame(cx);
            assert!(window.try_find("toolbox-root").is_some());
            assert!(window.try_find("toolbox-home").is_some());
            assert!(window.find_by_label("JSON 格式化").bounds().size.width > px(0.));

            click_label(window, cx, "加密解密");
            assert!(window.try_find("toolbox-home").is_some());
            assert!(window.find_by_label("MD5 在线加密").bounds().size.width > px(0.));
            assert!(
                app.read(cx).state.read(cx).category() == Category::Encrypt,
                "分类筛选切到加密解密"
            );

            click_label(window, cx, "全部");
            click_label(window, cx, "JSON 格式化");
            assert!(
                window.try_find("toolbox-json-page").is_some(),
                "点卡片打开 JSON 工具"
            );
            assert!(window.try_find("toolbox-home").is_none());

            click_label(window, cx, "工具列表");
            assert!(window.try_find("toolbox-home").is_some(), "返回工具目录");
            assert!(window.try_find("toolbox-json-page").is_none());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn every_tool_page_renders(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let slot = Rc::new(RefCell::new(None));
        let slot_for_window = slot.clone();
        let handle = cx.add_window(move |window, cx| {
            let app = cx.new(|cx| ToyToolsApp::new(window, cx));
            *slot_for_window.borrow_mut() = Some(app.clone());
            let root = cx.new(|cx| Root::new(app, window, cx));
            Harness { root }
        });

        cx.update_window(handle.into(), |_, window, cx| {
            let app = slot.borrow().clone().expect("工具箱已创建");
            for tool in ToolId::ALL {
                app.update(cx, |app, cx| {
                    app.state.update(cx, |state, cx| state.open_tool(tool, cx));
                });
                window.render_frame(cx);
                let page_id = SharedString::from(format!("toolbox-{}-page", tool.key()));
                assert!(
                    window.try_find(page_id).is_some(),
                    "{} 工具页应能渲染",
                    tool.label()
                );
            }
        })
        .unwrap();
    }

    #[gpui_kit::test]
    async fn opens_current_tool_in_a_new_window(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let slot = Rc::new(RefCell::new(None));
        let slot_for_window = slot.clone();
        let handle = cx.add_window(move |window, cx| {
            let app = cx.new(|cx| ToyToolsApp::new(window, cx));
            *slot_for_window.borrow_mut() = Some(app.clone());
            let root = cx.new(|cx| Root::new(app, window, cx));
            Harness { root }
        });
        let main_window = handle.into();

        cx.update_window(main_window, |_, window, cx| {
            let app = slot.borrow().clone().expect("工具箱已创建");
            app.update(cx, |app, cx| {
                app.state
                    .update(cx, |state, cx| state.open_tool(ToolId::Timestamp, cx));
            });
            window.render_frame(cx);
            assert!(window.try_find("toolbox-open-window").is_some());
            click_label(window, cx, "在新窗口打开");
        })
        .unwrap();

        cx.run_until_parked();
        let windows = cx.windows();
        assert_eq!(windows.len(), 2, "点击后应打开一个独立窗口");
        let tool_window = windows
            .into_iter()
            .find(|window| *window != main_window)
            .expect("找到新打开的工具窗口");

        cx.update_window(tool_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("toolbox-timestamp-page").is_some(),
                "新窗口显示当前工具"
            );
            assert!(
                window.try_find("toolbox-back").is_none(),
                "独立窗口没有工具列表返回按钮"
            );
            assert!(
                window.try_find("toolbox-open-window").is_none(),
                "独立窗口不再重复提供在新窗口打开"
            );
        })
        .unwrap();
    }
}
