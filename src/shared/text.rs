//! 可以选中、可以复制的文本。
//!
//! 界面上的字默认只是画出来的一块颜色：鼠标划不过去，`Ctrl+C` 也没有可操作的
//! 对象。而这个程序里到处是要抄走的字符串——仓库全名、分类路径、发现地址、
//! 数据库放在哪——所以内容性的文本都走这里。
//!
//! 底下用的是 `gpui-base` 的窗口级选中：它把每一段文本登记成一个「可选中片段」，
//! 窗口外壳（`Root`）负责画选中底色、处理 `Ctrl+C`。这里只负责给每个片段一个
//! 安稳的身份。
//!
//! 一行字要截断时**不要用** `.truncate()`：它带的省略号（`TextOverflow::Ellipsis`）
//! 会让拖动划选取不到坐标对应的字符，只剩双击还能选中。换成
//! `.whitespace_nowrap().overflow_hidden()`——同样是一行裁切，只是末尾没有「…」。

use gpui_kit::base::SelectableText;
use gpui_kit::component::menu::{ContextMenu, ContextMenuExt, PopupMenuItem};
use gpui_kit::*;

/// 一段能划选、能复制的文本。
///
/// 身份取**代码位置**：同一处代码画出来的字换了（仓库改了名、路径变了），元素
/// 还是同一个，选中不会莫名其妙跳到别处；不同的调用位置又天然拿到不同的身份，
/// 不必给每一处现编一个名字。
///
/// 同一个代码位置、同一个父元素下要渲染出**多份**时（循环、列表行）不能用它，
/// 见 [`copyable_as`]。
#[track_caller]
pub fn copyable(text: impl Into<SharedString>) -> SelectableText {
    SelectableText::new(
        ElementId::CodeLocation(*core::panic::Location::caller()),
        text,
    )
}

/// 显式指定身份的版本。
///
/// 用在同一处代码会渲染出多份的地方：身份里带上那一份自己的东西（仓库名、
/// 地址、分类路径），两份才不会认成同一个元素。
pub fn copyable_as(id: impl Into<ElementId>, text: impl Into<SharedString>) -> SelectableText {
    SelectableText::new(id, text)
}

/// 给一段能划选的文本加上右键「复制」菜单。
///
/// 菜单项复制**打开菜单那一刻**窗口里选中的那一段，而不是整块文字；没有选中时
/// 菜单项是灰的。选中要在菜单打开时抓下来：按下菜单项会把窗口里的选中清掉，
/// 等到点击回调里再读就只剩空字符串了。
/// `id` 在同一屏里必须唯一，列表里要带上这一行自己的标识。
pub fn with_copy_menu(
    id: impl Into<ElementId>,
    child: impl IntoElement,
) -> ContextMenu<Stateful<Div>> {
    div()
        .id(id)
        .context_menu(|menu, window, cx| {
            let selected = gpui_kit::base::TextSelection::selected_text(window, cx)
                .trim()
                .to_string();
            menu.item(
                PopupMenuItem::new("复制")
                    .disabled(selected.is_empty())
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(selected.clone()));
                    }),
            )
        })
        .child(child)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::TestAppContext;
    use gpui_kit::component::v_flex;
    use gpui_kit::test::TestWindowExt as _;

    /// 一个最小界面：一整行能点，行里那段字能选。真实界面里这两件事经常挤在
    /// 同一处（下拉框的每一行、仓库列表的每一行），所以这里就按那个形状摆。
    struct Row {
        clicks: Rc<Cell<usize>>,
    }

    impl Render for Row {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.clicks.clone();
            div()
                .id("row")
                .test_support()
                .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
                .child(
                    div()
                        .id("row-text")
                        .test_support()
                        .child(copyable("仓库名 owner/repo")),
                )
        }
    }

    struct ClippedLine {
        text: SharedString,
        focus: FocusHandle,
    }

    impl Render for ClippedLine {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            v_flex()
                .size_full()
                .p_4()
                .track_focus(&self.focus)
                .child(with_copy_menu(
                    "clipped-line-menu",
                    div()
                        .id("clipped-line")
                        .test_support()
                        .w(px(320.))
                        .text_xs()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(copyable_as("clipped-line-text", self.text.clone())),
                ))
        }
    }

    /// 这条测试盯两个叠在一起的坑：
    ///
    /// - 外层用 `.truncate()`（`TextOverflow::Ellipsis`）时，拖动划选的坐标映射
    ///   会失效，只剩双击能选中；换成 `whitespace_nowrap + overflow_hidden` 才行。
    /// - 右键菜单里的「复制」要复制窗口当前的选中，而不是整段文字。
    #[gpui_kit::test]
    fn dragging_selects_and_copying_a_clipped_line(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);

        let text = "https://github.com/trending?since=daily&spoken_language_code=";
        let expected = Rc::new(std::cell::RefCell::new(String::new()));
        let (_, vcx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| ClippedLine {
                text: text.into(),
                focus: cx.focus_handle(),
            });
            gpui_kit::component::Root::new(view, window, cx)
        });

        vcx.update(|window, cx| {
            window.render_frame(cx);
            let bounds = window.find("clipped-line").bounds();
            let y = bounds.center().y;
            window.drag(
                point(bounds.left() + px(2.), y),
                point(bounds.right() - px(2.), y),
                cx,
            );
            window.render_frame(cx);

            let selected = gpui_kit::base::TextSelection::selected_text(window, cx);
            assert!(
                selected.starts_with("https://github.com/trending"),
                "拖动要能选中这段地址，实际选中：{selected:?}"
            );

            *expected.borrow_mut() = selected.clone();

            // 真实界面里 AppShell 会在鼠标按下时把焦点接到自己身上，Ctrl+C
            // 才有一条冒泡到 Root 的路；测试窗口里就手动给这份视图焦点。
            window.focus_next(cx);
            window.press("ctrl-c", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some(selected),
                "Ctrl+C 要把选中的地址写进剪贴板"
            );

            cx.write_to_clipboard(ClipboardItem::new_string("sentinel".to_string()));
            window.right_click("clipped-line", cx);
        });

        // 菜单实体是在右键的延迟回调里建出来的，要等效果跑完再画一帧。
        vcx.run_until_parked();
        vcx.update(|window, cx| {
            let _ = window.draw(cx);
            assert!(
                window.try_find("popup-menu").is_some(),
                "右键要弹出复制菜单"
            );
            window.click("popup-menu", cx);
        });

        // 点菜单会把窗口里的选中清掉，所以「复制」用的是菜单打开时抓下来的
        // 那一段文字（这也是它必须在那时候抓的原因）。
        vcx.update(|_, cx| {
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some(expected.borrow().clone()),
                "菜单里的复制也只复制选中的那一段"
            );
        });
    }

    #[gpui_kit::test]
    fn clicking_text_still_reaches_the_row_around_it(cx: &mut TestAppContext) {
        let clicks = Rc::new(Cell::new(0));
        let handle = cx.add_window(|_, _| Row {
            clicks: clicks.clone(),
        });

        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            // 点的是**文字那一块**的中心，不是行里的空白处。
            window.click("row-text", cx);
        })
        .unwrap();

        assert_eq!(clicks.get(), 1, "点在可选中的文字上，外层的点击照样要收到");
    }
}
