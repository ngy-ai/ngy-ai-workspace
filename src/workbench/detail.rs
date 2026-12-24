//! 右侧详情区：选中群的 `@我 / @所有人` 消息流，或与某个联系人的单聊记录。

use chrono::{DateTime, Local};
use gpui_kit::component::bubble::{Bubble, BubbleVariant};
use gpui_kit::component::message::{Message, MessageAlignment, MessageContent, MessageHeader};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, Size as ComponentSize, StyledExt as _,
    avatar::Avatar,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::format;
use super::{ChatDetailState, DataState, Workbench, WorkbenchTab};
use crate::dingtalk::{ChatMessage, MentionMessage, WorkbenchData};

/// 详情头高度（与左侧页签区视觉对齐）。
const DETAIL_HEADER_REMS: f32 = 4.;

impl Workbench {
    pub(super) fn render_detail(&self, cx: &mut Context<Self>) -> AnyElement {
        let background = cx.theme().background;
        let foreground = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
        let pane = || {
            v_flex()
                .flex_1()
                .h_full()
                .min_w_0()
                .min_h_0()
                .bg(background)
                .text_color(foreground)
        };

        match &self.data {
            DataState::Loading => pane()
                .items_center()
                .justify_center()
                .px_6()
                .child(
                    v_flex()
                        .max_w(rems(28.))
                        .items_center()
                        .gap_3()
                        .text_center()
                        .child(
                            Spinner::new()
                                .with_size(ComponentSize::Large)
                                .color(muted),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_medium()
                                .child("正在读取钉钉本地数据…"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .whitespace_normal()
                                .child(
                                    "首次读取需要解密本机钉钉的数据快照，约需数秒；之后的刷新会直接复用快照。",
                                ),
                        ),
                )
                .into_any_element(),
            DataState::Failed(message) => pane()
                .items_center()
                .justify_center()
                .px_6()
                .child(
                    v_flex()
                        .max_w(rems(30.))
                        .items_center()
                        .gap_3()
                        .text_center()
                        .child(
                            Icon::new(IconName::CircleAlert)
                                .with_size(ComponentSize::Large)
                                .text_color(danger),
                        )
                        .child(div().text_base().font_medium().child("无法读取钉钉消息"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .whitespace_normal()
                                .child(message.clone()),
                        )
                        .child(
                            Button::new("retry-load")
                                .primary()
                                .label("重试")
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.retry_load(window, cx);
                                })),
                        ),
                )
                .into_any_element(),
            DataState::Ready(data) => {
                let (header, body) = match self.active_tab {
                    WorkbenchTab::Mentions => self.mention_detail(data, cx),
                    WorkbenchTab::SingleChats => self.chat_detail_view(data, cx),
                };
                pane()
                    .child(header)
                    .when_some(self.refresh_error.clone(), |el, message| {
                        el.child(refresh_error_bar(message, cx))
                    })
                    .child(body)
                    .into_any_element()
            }
        }
    }

    /// 某个群的 `@我 / @所有人` 详情：头部 + 消息流（最新在前）。
    fn mention_detail(
        &self,
        data: &WorkbenchData,
        cx: &mut Context<Self>,
    ) -> (AnyElement, AnyElement) {
        let theme = cx.theme();
        let selected = self
            .selected_group
            .as_deref()
            .and_then(|cid| data.mention_groups.iter().find(|g| g.cid == cid))
            .or_else(|| data.mention_groups.first());

        let Some(group) = selected else {
            return (
                detail_header(
                    "@我 / @所有人".into(),
                    "还没有被 @ 或 @所有人 的记录".into(),
                    theme.foreground,
                    theme.muted_foreground,
                    theme.border,
                ),
                detail_empty_state(
                    IconName::Inbox,
                    "还没有 @我 / @所有人 的消息",
                    "群里有人 @你 或 @所有人 时，会按群列在左侧，点开就能看到每条消息。",
                    cx,
                ),
            );
        };

        let header = detail_header(
            group.title.clone().into(),
            format!("群聊 · {} 条 @我 / @所有人", group.count()).into(),
            theme.foreground,
            theme.muted_foreground,
            theme.border,
        );
        let now = Local::now();
        let total = group.mentions.len();
        let shown = total.min(self.mention_limit);
        let remaining = total.saturating_sub(shown);
        let body = v_flex()
            .id("mention-list-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .children(
                group
                    .mentions
                    .iter()
                    .take(shown)
                    .enumerate()
                    .map(|(index, mention)| {
                        mention_item(mention, index + 1 == shown && remaining == 0, &now, cx)
                    }),
            )
            .when(remaining > 0, |el| {
                el.child(
                    h_flex().w_full().justify_center().px_5().py_4().child(
                        Button::new("load-more-mentions")
                            .outline()
                            .small()
                            .label(format!("加载更多（已显示 {shown} / 共 {total} 条）"))
                            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.show_more_mentions();
                                cx.notify();
                            })),
                    ),
                )
            })
            .into_any_element();
        (header, body)
    }

    /// 单聊详情：头部 + 与选中联系人的最近聊天记录（按时间顺序，打开时滚动到底部）。
    fn chat_detail_view(
        &self,
        data: &WorkbenchData,
        cx: &mut Context<Self>,
    ) -> (AnyElement, AnyElement) {
        let theme = cx.theme();
        let selected = self
            .selected_chat
            .as_deref()
            .and_then(|cid| data.single_chats.iter().find(|c| c.cid == cid));

        let Some(chat) = selected else {
            return (
                detail_header(
                    "单聊".into(),
                    "还没有单聊会话".into(),
                    theme.foreground,
                    theme.muted_foreground,
                    theme.border,
                ),
                detail_empty_state(
                    IconName::User,
                    "还没有单聊消息",
                    "和同事的一对一聊天会按人列在左侧，点开就能看到最近的消息。",
                    cx,
                ),
            );
        };

        let now = Local::now();
        let last_active = format::full_time(chat.last_activity, &now);
        let subtitle = if chat.unread > 0 {
            format!("单聊 · 未读 {} 条 · 最近活跃 {}", chat.unread, last_active)
        } else {
            format!("单聊 · 最近活跃 {last_active}")
        };
        let header = detail_header(
            chat.peer_name.clone().into(),
            subtitle.into(),
            theme.foreground,
            theme.muted_foreground,
            theme.border,
        );

        let body: AnyElement = match &self.chat_detail {
            ChatDetailState::Ready { cid, messages } if cid == &chat.cid => {
                if messages.is_empty() {
                    detail_empty_state(
                        IconName::Inbox,
                        "还没有消息",
                        "这个单聊会话在本机暂时没有可显示的消息记录。",
                        cx,
                    )
                } else {
                    v_flex()
                        .id("chat-transcript")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.detail_scroll)
                        .child(
                            v_flex().w_full().px_5().py_4().gap_5().children(
                                messages
                                    .iter()
                                    .map(|message| chat_message_row(message, &now, cx)),
                            ),
                        )
                        .into_any_element()
                }
            }
            ChatDetailState::Failed { cid, message } if cid == &chat.cid => {
                let cid = chat.cid.clone();
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .px_6()
                    .text_center()
                    .child(
                        Icon::new(IconName::CircleAlert)
                            .with_size(ComponentSize::Large)
                            .text_color(theme.danger),
                    )
                    .child(div().text_sm().font_medium().child("读取聊天记录失败"))
                    .child(
                        div()
                            .max_w(rems(28.))
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .whitespace_normal()
                            .child(message.clone()),
                    )
                    .child(
                        Button::new("retry-chat")
                            .outline()
                            .small()
                            .label("重试")
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.open_chat_detail(cid.clone(), window, cx);
                            })),
                    )
                    .into_any_element()
            }
            _ => v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_3()
                .child(
                    Spinner::new()
                        .with_size(ComponentSize::Medium)
                        .color(theme.muted_foreground),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(format!("正在读取与 {} 的聊天记录…", chat.peer_name)),
                )
                .into_any_element(),
        };
        (header, body)
    }
}

fn detail_header(
    title: SharedString,
    subtitle: SharedString,
    foreground: Hsla,
    muted: Hsla,
    border: Hsla,
) -> AnyElement {
    h_flex()
        .h(rems(DETAIL_HEADER_REMS))
        .flex_none()
        .w_full()
        .px_5()
        .gap_3()
        .items_center()
        .border_b_1()
        .border_color(border)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(rems(0.125))
                .child(
                    div()
                        .text_base()
                        .font_semibold()
                        .text_color(foreground)
                        .truncate()
                        .child(title),
                )
                .child(div().text_xs().text_color(muted).truncate().child(subtitle)),
        )
        .into_any_element()
}

fn refresh_error_bar(message: String, cx: &mut Context<Workbench>) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .flex_none()
        .w_full()
        .px_5()
        .py_2()
        .gap_2()
        .items_center()
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .child(
            Icon::new(IconName::CircleAlert)
                .small()
                .text_color(theme.warning),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .line_clamp(2)
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(format!("刷新失败，当前显示的是上一次的数据：{message}")),
        )
        .child(
            Button::new("retry-refresh")
                .ghost()
                .small()
                .label("重试")
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.refresh(window, cx);
                })),
        )
        .into_any_element()
}

fn detail_empty_state(
    icon: IconName,
    title: &'static str,
    description: &'static str,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_2()
        .px_8()
        .text_center()
        .child(
            Icon::new(icon)
                .with_size(ComponentSize::Large)
                .text_color(muted.opacity(0.55)),
        )
        .child(
            div()
                .text_base()
                .font_medium()
                .text_color(theme.foreground)
                .child(title),
        )
        .child(
            div()
                .max_w(rems(26.))
                .text_xs()
                .text_color(muted)
                .whitespace_normal()
                .child(description),
        )
        .into_any_element()
}

/// `@我 / @所有人` 消息流中的一条：发送人 + 时间 + 正文。
fn mention_item(
    mention: &MentionMessage,
    is_last: bool,
    now: &DateTime<Local>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    v_flex()
        .w_full()
        .min_w_0()
        .gap(rems(0.5))
        .px_5()
        .py_4()
        .when(!is_last, |el| el.border_b_1().border_color(theme.border))
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .items_center()
                .gap_2()
                .child(
                    Avatar::new()
                        .name(mention.sender_name.clone())
                        .with_size(px(28.)),
                )
                .child(
                    div()
                        .flex_none()
                        .text_sm()
                        .font_medium()
                        .text_color(theme.foreground)
                        .child(mention.sender_name.clone()),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(format::full_time(mention.created_at, now)),
                ),
        )
        .child(
            div()
                .pl(rems(2.25))
                .min_w_0()
                .text_sm()
                .line_height(relative(1.6))
                .text_color(theme.foreground)
                .whitespace_normal()
                .child(mention.text.clone()),
        )
        .into_any_element()
}

/// 单聊记录中的一条消息：自己发的右对齐（浅色主色气泡），对方发的左对齐并带头像。
fn chat_message_row(message: &ChatMessage, now: &DateTime<Local>, cx: &App) -> AnyElement {
    let alignment = if message.is_me {
        MessageAlignment::End
    } else {
        MessageAlignment::Start
    };
    let variant = if message.is_me {
        BubbleVariant::Tinted
    } else {
        BubbleVariant::Secondary
    };
    let header = format!(
        "{} · {}",
        message.sender_name,
        format::full_time(message.created_at, now)
    );

    let mut row = Message::new()
        .id(ElementId::named_usize(
            "chat-message",
            message.mid.max(0) as usize,
        ))
        .alignment(alignment)
        .header(MessageHeader::new().child(header))
        .content(
            MessageContent::new().bubble(
                Bubble::new().with_variant(variant).child(
                    div()
                        .min_w_0()
                        .text_sm()
                        .line_height(relative(1.6))
                        .whitespace_normal()
                        .child(message.text.clone()),
                ),
            ),
        );
    if !message.is_me {
        row = row.avatar(
            Avatar::new()
                .name(message.sender_name.clone())
                .with_size(px(32.)),
        );
    }
    let _ = cx;
    row.into_any_element()
}
