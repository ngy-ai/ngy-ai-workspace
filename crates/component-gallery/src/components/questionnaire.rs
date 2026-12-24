//! Questionnaire 问卷示例
//!
//! 参考：https://gpui-kit.com/zh-CN/component/questionnaire/
//! 要点：`QuestionnaireState::new(items, cx)` 由定义构建状态，所有零件共享同一个状态；
//! 组合 `QuestionnaireItem` / `QuestionnaireChoices` / `QuestionnaireActions` 渲染UI。
//! 顶部配置项实时切换必填校验、禁用状态与题目描述。

use crate::example::ComponentExample;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _,
    questionnaire::{
        Questionnaire, QuestionnaireActions, QuestionnaireChoice, QuestionnaireChoiceDefinition,
        QuestionnaireChoices, QuestionnaireDescription, QuestionnaireError, QuestionnaireItem,
        QuestionnaireItemDefinition, QuestionnaireNext, QuestionnairePrevious,
        QuestionnaireProgress, QuestionnaireState, QuestionnaireSubmit, QuestionnaireTitle,
    },
    v_flex,
};
use gpui_kit::*;

static FLAGS: &[(&str, &str, bool)] = &[
    ("questionnaire-required", "required", true),
    ("questionnaire-disabled", "disabled", false),
];
static CHOICES: &[(&str, &str, &[&str], usize)] = &[(
    "questionnaire-description",
    "description",
    &["选择一个方向后会自动进入下一题。", "请选择一项后继续。"],
    0,
)];

pub(crate) fn render(
    example: &ComponentExample,
    _window: &mut Window,
    cx: &mut Context<ComponentExample>,
) -> impl IntoElement {
    let required = example.options.flag("questionnaire-required", true);
    let disabled = example.options.flag("questionnaire-disabled", false);
    let description_index = example.options.choice("questionnaire-description", 0);
    let description = ["选择一个方向后会自动进入下一题。", "请选择一项后继续。"][description_index];

    let options = example.options_panel(cx, FLAGS, CHOICES);

    let items = vec![
        QuestionnaireItemDefinition::new("direction", "下一步先做什么？")
            .with_required(required)
            .with_description(description)
            .with_choices([
                QuestionnaireChoiceDefinition::new("delegation", "委托给专家"),
                QuestionnaireChoiceDefinition::new("prompts", "补充提示"),
            ]),
        QuestionnaireItemDefinition::new("detail", "需要多详细？")
            .with_disabled(disabled)
            .with_choices([
                QuestionnaireChoiceDefinition::new("focused", "聚焦要点"),
                QuestionnaireChoiceDefinition::new("full", "完整流程"),
            ]),
    ];
    let state = cx.new(|cx| QuestionnaireState::new(items, cx).expect("valid questionnaire"));
    let content = Questionnaire::new(&state)
        .child(QuestionnaireProgress::new(&state))
        .child(
            QuestionnaireItem::new(&state, "direction")
                .child(QuestionnaireTitle::new(&state, "direction"))
                .child(QuestionnaireDescription::new(&state, "direction"))
                .child(
                    QuestionnaireChoices::new(&state, "direction")
                        .child(QuestionnaireChoice::new(&state, "direction", "delegation"))
                        .child(QuestionnaireChoice::new(&state, "direction", "prompts")),
                )
                .child(QuestionnaireError::new(&state, "direction")),
        )
        .child(
            QuestionnaireItem::new(&state, "detail")
                .child(QuestionnaireTitle::new(&state, "detail"))
                .child(
                    QuestionnaireChoices::new(&state, "detail")
                        .child(QuestionnaireChoice::new(&state, "detail", "focused"))
                        .child(QuestionnaireChoice::new(&state, "detail", "full")),
                )
                .child(QuestionnaireError::new(&state, "detail")),
        )
        .child(
            QuestionnaireActions::new(&state)
                .child(QuestionnairePrevious::new(&state))
                .child(QuestionnaireNext::new(&state))
                .child(QuestionnaireSubmit::new(&state)),
        );

    v_flex()
        .w_full()
        .gap_6()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().font_semibold().child("Questionnaire 示例"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("问卷一次展示一个问题，支持选择、必填校验、进度与前后导航。"),
                ),
        )
        .child(options)
        .child(
            div()
                .w_full()
                .p_6()
                .rounded_xl()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(content),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("QuestionnaireState::new(items, cx) 创建状态；每个零件需映射 schema 中的项；QuestionnaireActions 提供上一步/下一步/提交。"),
        )
}

crate::component_test!("questionnaire");

#[cfg(test)]
mod config_tests {
    #[gpui_kit::test]
    async fn config_controls(cx: &mut gpui_kit::TestAppContext) {
        crate::verify::verify_example_options(
            "questionnaire",
            &[
                ("questionnaire-required", true),
                ("questionnaire-disabled", false),
            ],
            &[(
                "questionnaire-description",
                &["选择一个方向后会自动进入下一题。", "请选择一项后继续。"],
                0,
            )],
            cx,
        )
        .await;
    }
}
