// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-07 keeps private understanding and independently disclosed stance separate.
use crate::controls::{DetailDisclosure, EmptyState, FeedbackMessage, Tone};
use crate::form::LandingReads;
use crate::i18n::{use_text, Msg, Text};
use crate::member_states::{member_rows, MemberStateTable, StanceKind};
use crate::permission_panel::{PanelRow, PermissionPanel};
use crate::topic_frame::{AgreementSnapshot, TopicFrameState, UnderstandingSnapshot};
use crate::understanding_forms::{
    check_blocked, CheckForm, KeyQuestionForm, StanceForm, UnderstandingStep, UnderstandingStepLink,
};
use crate::workbench::utc;
use dioxus::prelude::*;
#[cfg(feature = "server")]
use ideapot_kernel::Uuid;
use ideapot_wire::understanding::*;
use std::rc::Rc;

#[cfg(feature = "server")]
fn service(
) -> Result<ideapot_application::services::understanding::TopicUnderstandingService, ServerFnError>
{
    let state = crate::app_state::app_state();
    Ok(
        ideapot_application::services::understanding::TopicUnderstandingService::new(
            state
                .workbench_read
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            state
                .topic_access
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            state
                .topic_content
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            state.clock_port.clone(),
            state.ai_session_read.clone(),
        ),
    )
}
#[cfg(feature = "server")]
pub async fn read_topic_understanding(
    topic_id: String,
) -> Result<TopicUnderstandingWire, ServerFnError> {
    let actor = crate::workbench::principal().await?;
    let actor_id = Uuid::parse_str(&actor.actor.id)
        .map_err(|_| ServerFnError::new(crate::machine_text::NOT_FOUND))?;
    let topic_id = Uuid::parse_str(&topic_id)
        .map_err(|_| ServerFnError::new(crate::machine_text::NOT_FOUND))?;
    service()?
        .read(actor_id, topic_id)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}
#[server]
pub async fn read_topic_understanding_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<TopicUnderstandingWire>, ServerFnError> {
    let actor = crate::workbench::principal().await?;
    let actor_id = Uuid::parse_str(&actor.actor.id)
        .map_err(|_| ServerFnError::new(crate::machine_text::NOT_FOUND))?;
    let topic_id = Uuid::parse_str(&topic_id)
        .map_err(|_| ServerFnError::new(crate::machine_text::NOT_FOUND))?;
    let (value, position) = service()?
        .read_reflected(actor_id, topic_id)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}
#[server]
pub async fn submit_understanding(
    request: UnderstandingCommandWire,
) -> Result<ideapot_wire::WorkbenchResultWire, ServerFnError> {
    let actor = crate::workbench::principal().await?;
    let state = crate::app_state::app_state();
    ideapot_application::services::understanding::handle_understanding(
        state
            .topic_commit
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        ideapot_application::services::understanding::UnderstandingReads {
            reads: state
                .workbench_read
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            access: state
                .topic_access
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            sessions: state.ai_session_read.as_deref(),
        },
        state.id_port.as_ref(),
        state.clock_port.as_ref(),
        &actor,
        request,
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// The kinds of change that make the understanding read start again.
const UNDERSTANDING_KINDS: &[ideapot_wire::ChangeKind] = &[
    ideapot_wire::ChangeKind::Topic,
    ideapot_wire::ChangeKind::Understanding,
    ideapot_wire::ChangeKind::AiSession,
];

/// The frame's understanding read. It runs in the frame, not in the panel:
/// the four screens share it, moving between them never reads again, and a
/// failed refresh leaves the last applied read in place. A confirmed S-07
/// submission (`revision`) and an explicit read again (`reload`) start it
/// again.
pub(crate) fn use_understanding_read(
    topic_id: String,
    revision: Signal<u64>,
    reload: Signal<u64>,
    latch: Signal<crate::topic_frame::FrameLatch>,
) -> crate::topic_frame::PanelRead<crate::topic_frame::UnderstandingSnapshot> {
    crate::topic_frame::use_panel_read(
        crate::topic_frame::FrameRead::Understanding,
        UNDERSTANDING_KINDS,
        topic_id,
        revision,
        reload,
        latch,
        read_topic_understanding_reflected,
    )
}

/// The understanding screen's panel: the table of members, who can see what,
/// the key questions, the viewer's own understanding checks and stances, and
/// the stances shared with the viewer. It reads nothing itself: the frame's
/// understanding and agreement reads are drawn, and the forms keep their
/// states in the frame.
#[component]
pub fn TopicUnderstanding() -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let hydrated = crate::topic_frame::use_hydrated();
    let snapshot = frame.understanding.snapshot();
    let agreement = frame.agreement.snapshot();
    let failed = frame.understanding.failed();
    let agreement_failed = frame.agreement.failed();
    let version = snapshot
        .as_ref()
        .map(|read| read.data.topic_version.to_string());
    rsx! {
        section {
            id: "understanding",
            class: "alignment-record",
            "data-component": "alignment-record",
            "data-hydrated": "{hydrated}",
            "data-topic-version": version,
            if let Some(read) = snapshot {
                UnderstandingBody { read, agreement, agreement_failed }
            } else if failed {
                FeedbackMessage {
                    id: "understanding-load-failed",
                    tone: Tone::Error,
                    text: t.get(Msg::UnderstandingLoadFailed).into_owned(),
                }
            } else {
                p { role: "status", class: "type-meta", "{t.get(Msg::UnderstandingLoading)}" }
            }
        }
    }
}

#[component]
fn UnderstandingBody(
    read: Rc<UnderstandingSnapshot>,
    agreement: Option<Rc<AgreementSnapshot>>,
    agreement_failed: bool,
) -> Element {
    let t = use_text();
    let data = read.data.clone();
    let reload = read.reload;
    let reads = LandingReads {
        workbench: None,
        understanding: Some(data.clone()),
        agreement: agreement.as_ref().map(|read| read.data.clone()),
        session: None,
        sent: None,
        incoming: None,
        concepts: None,
        impact: None,
        executions: None,
        artifacts: None,
        handoff: None,
        client_relay: None,
        sharing_policy: None,
        notifications: None,
    };
    let latest_check = data.my_checks.first().cloned();
    let latest_check_current = latest_check
        .as_ref()
        .is_some_and(|check| check.topic_version == data.topic_version);
    let visibility_rows = vec![
        PanelRow::new(Msg::VisKeyQuestions, Msg::VisKeyQuestionsValue),
        PanelRow::new(Msg::VisOwn, Msg::VisOwnValue),
        PanelRow::new(Msg::VisStances, Msg::VisStancesValue),
        PanelRow::new(Msg::VisStatements, Msg::VisStatementsValue),
    ];
    rsx! {
        div { class: "stack", "data-reflected-cursor": "{read.cursor}",
            UnderstandingSummary {
                data: data.clone(),
                statement_offered: agreement
                    .as_ref()
                    .is_some_and(|agreement| agreement.data.viewer_related && agreement.data.decision.is_some()),
            }
            if let Some(agreement) = &agreement {
                MemberStateTable {
                    rows: member_rows(&agreement.data, Some(&data)),
                    decision_area: false,
                }
            } else if agreement_failed {
                FeedbackMessage {
                    id: "understanding-decision-load-failed",
                    tone: Tone::Error,
                    text: t.get(Msg::DecisionLoadFailed).into_owned(),
                }
            } else {
                p { role: "status", class: "type-meta", "{t.get(Msg::DecisionLoading)}" }
            }
            PermissionPanel {
                id: "understanding-visibility",
                heading: Msg::VisibilityHeading,
                rows: visibility_rows,
            }
            section { class: "stack", "aria-labelledby": "key-questions-heading",
                h3 { id: "key-questions-heading", class: "type-label", "{t.get(Msg::KeyQuestionsHeading)}" }
                if data.key_questions.is_empty() {
                    EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
                } else {
                    ol { class: "item-list",
                        for question in data.key_questions.iter() {
                            li {
                                key: "{question.question_id}",
                                id: crate::form::record_anchor("key-question", &question.question_id),
                                class: "alignment-record__entry",
                                tabindex: "-1",
                                p { class: "alignment-record__text", "{question.question}" }
                                p { class: "type-meta", "{question.posed_by} · {utc(question.posed_at_micros, &t)}" }
                            }
                        }
                    }
                }
                KeyQuestionForm { wire: data.clone(), reads: reads.clone(), reload_generation: reload }
            }
            section { class: "stack", "aria-labelledby": "your-understanding-heading",
                h3 { id: "your-understanding-heading", class: "type-label", "{t.get(Msg::YourUnderstandingHeading)}" }
                if let Some(set) = &data.my_key_questions {
                    PrivateKeyQuestions {
                        set: set.clone(),
                        topic_version: data.topic_version,
                        latest_check_current,
                    }
                }
                CheckForm { wire: data.clone(), reads: reads.clone(), reload_generation: reload }
                if let Some(check) = latest_check {
                    CheckRecord { check: check.clone(), latest: true }
                    if check.invalidation.is_some() {
                        p { {t.get(Msg::CheckAgain { version: data.topic_version }).into_owned()} }
                    }
                    if check_has_change_reason(&check) {
                        crate::topic_links::InAppLink {
                            id: "understanding-impact-link".to_owned(),
                            class: "link-control".to_owned(),
                            href: crate::impact::impact_href(data.topic_id),
                            "{t.get(Msg::ReviewImpact)}"
                        }
                    }
                    if check.topic_version != data.topic_version {
                        p { {t.get(Msg::RecordedForVersion { recorded: check.topic_version, current: data.topic_version }).into_owned()} }
                    }
                } else {
                    EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
                }
                if data.my_checks.len() > 1 {
                    DetailDisclosure {
                        id: "understanding-history",
                        summary: t.get(Msg::UnderstandingHistory).into_owned(),
                        for check in data.my_checks.iter().skip(1) {
                            CheckRecord { key: "{check.alignment_id}", check: check.clone() }
                        }
                    }
                }
            }
            section { class: "stack", "aria-labelledby": "your-stance-heading",
                h3 { id: "your-stance-heading", class: "type-label", "{t.get(Msg::YourStanceHeading)}" }
                StanceForm { wire: data.clone(), reads: reads.clone(), reload_generation: reload }
                if let Some(stance) = data.my_stances.first() {
                    p { "{t.get(Msg::CurrentStance)}" }
                    StanceRecord { stance: stance.clone() }
                } else {
                    EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
                }
                if data.my_stances.len() > 1 {
                    DetailDisclosure {
                        id: "stance-history",
                        summary: t.get(Msg::StanceHistory).into_owned(),
                        for stance in data.my_stances.iter().skip(1) {
                            StanceRecord { key: "{stance.stance_id}", stance: stance.clone() }
                        }
                    }
                }
            }
            DetailDisclosure {
                id: "shared-stances",
                summary: t.get(Msg::SharedStancesSummary { count: data.shared_stances.len() }).into_owned(),
                if data.shared_stances.is_empty() {
                    EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
                }
                for stance in data.shared_stances.iter() {
                    StanceRecord { key: "{stance.stance_id}", stance: stance.clone() }
                }
            }
        }
    }
}

/// What the viewer needs first (12.27): where their own understanding stands,
/// in the words of the record below, and the one thing to do next: add a key
/// question while there is nothing to check against, check understanding
/// while it is not aligned at the current version, otherwise state a position
/// when the decision offers it. The detailed records, who can see what, the
/// history and the impact route stay below.
#[component]
fn UnderstandingSummary(data: Rc<TopicUnderstandingWire>, statement_offered: bool) -> Element {
    let t = use_text();
    let topic_id = data.topic_id;
    let statement_form =
        try_use_context::<TopicFrameState>().map(|frame| frame.agreement_forms.statement);
    let latest = data.my_checks.first();
    let aligned_now = latest.is_some_and(|check| {
        check.topic_version == data.topic_version
            && check.outcome == crate::machine_text::OUTCOME_ALIGNED
            && check.invalidation.is_none()
    });
    let outcome = latest.map(|check| check_outcome(check, t));
    let recorded_for = latest
        .filter(|check| check.topic_version != data.topic_version)
        .map(|check| {
            t.get(Msg::RecordedForVersion {
                recorded: check.topic_version,
                current: data.topic_version,
            })
            .into_owned()
        });
    let blocked = check_blocked(&data);
    let decision_href =
        crate::topic_links::area_path(&topic_id.to_string(), crate::workspace_nav::Area::Decision);
    let target = decision_href.clone();
    let check_label = t.get(Msg::AgreeCheckLink {
        version: data.topic_version,
    });
    rsx! {
        section {
            id: "understanding-summary",
            class: "stack",
            "aria-labelledby": "understanding-summary-heading",
            h2 { id: "understanding-summary-heading", class: "type-heading", "{t.get(Msg::UnderstandingSummaryHeading)}" }
            if let Some(outcome) = outcome {
                p { "{outcome}" }
            } else {
                p { "{t.get(Msg::UnderstandingSummaryNone)}" }
            }
            if let Some(recorded_for) = recorded_for {
                p { "{recorded_for}" }
            }
            if blocked {
                UnderstandingStepLink {
                    id: "understanding-next-action".to_owned(),
                    topic_id,
                    step: UnderstandingStep::KeyQuestion,
                    "{t.get(Msg::AddKeyQuestionOpen)}"
                }
            } else if !aligned_now {
                UnderstandingStepLink {
                    id: "understanding-next-action".to_owned(),
                    topic_id,
                    step: UnderstandingStep::Check,
                    "{check_label}"
                }
            } else if statement_offered {
                a {
                    id: "understanding-next-action",
                    class: "link-control",
                    href: "{decision_href}",
                    onclick: move |event: MouseEvent| {
                        let Some(statement_form) = statement_form else {
                            return;
                        };
                        if !crate::topic_links::moves_through_router(event.modifiers().is_empty(), &target) {
                            return;
                        }
                        event.prevent_default();
                        let mut statement = statement_form.slot(ideapot_kernel::Uuid::nil()).on_demand;
                        if !statement.peek().open {
                            statement.write().opened();
                        }
                        navigator().push(target.clone());
                        crate::section_scroll::focus_first_field_when_shown("record-statement-form");
                    },
                    "{t.get(Msg::RecordStatementOpen)}"
                }
            }
        }
    }
}

/// The sentence for a recorded check: aligned at its version, or held with how
/// many questions are unanswered or marked as not understood.
fn check_outcome(check: &AlignmentCheckWire, t: Text) -> String {
    let unresolved = check
        .answers
        .iter()
        .filter(|answer| {
            answer
                .answer
                .as_ref()
                .is_none_or(|text| text.trim().is_empty())
                || answer.meaning_unclear
        })
        .count()
        + check
            .personal_answers
            .iter()
            .filter(|answer| {
                answer
                    .answer
                    .as_ref()
                    .is_none_or(|text| text.trim().is_empty())
                    || answer
                        .marks
                        .iter()
                        .any(|mark| mark.mark == MisunderstandingMarkWire::Unmarked)
            })
            .count();
    if check.outcome == crate::machine_text::OUTCOME_ALIGNED {
        t.get(Msg::CheckAligned {
            version: check.topic_version,
        })
        .into_owned()
    } else {
        t.get(Msg::CheckHeld {
            version: check.topic_version,
            unresolved,
        })
        .into_owned()
    }
}

/// The latest check shows a "No longer current" or generic context-change
/// reason; the impact review lists what changed.
fn check_has_change_reason(check: &AlignmentCheckWire) -> bool {
    check.invalidation.is_some() || !check.invalidation_reasons.is_empty() || check.context_changed
}

#[component]
fn CheckRecord(check: AlignmentCheckWire, #[props(default)] latest: bool) -> Element {
    let t = use_text();
    let outcome = check_outcome(&check, t);
    let any_disagreement = check.personal_answers.iter().any(|answer| {
        answer
            .marks
            .iter()
            .any(|mark| mark.mark == MisunderstandingMarkWire::Disagree)
    });
    rsx! {
        article {
            id: crate::form::record_anchor("check", &check.alignment_id),
            class: "alignment-record__entry",
            tabindex: "-1",
            "data-latest": if latest { "true" },
            p { "{outcome}" }
            if let Some(cause) = &check.invalidation {
                p { {t.get(Msg::CheckInvalidated { version: cause.topic_version }).into_owned()} }
                if check.invalidation_reasons.is_empty() || cause.cause.is_none() {
                    p { role: "alert", "{invalidation_text(cause, t)}" }
                }
            }
            if !check.invalidation_reasons.is_empty() {
                for reason in &check.invalidation_reasons {
                    p { role: "alert", "{reason}" }
                }
            } else if check.context_changed {
                p { "{t.get(Msg::CheckContextChanged)}" }
            }
            p { "{check.reason}" }
            p { "{utc(check.recorded_at_micros, &t)}" }
            for answer in &check.answers {
                div {
                    p { "{answer.question}" }
                    p { "{answer.answer.clone().unwrap_or_else(|| t.get(Msg::Unanswered).into_owned())}" }
                    if answer.meaning_unclear {
                        p { "{t.get(Msg::MeaningUnclear)}" }
                    }
                }
            }
            if !check.personal_answers.is_empty() {
                p { "{t.get(Msg::PrivateAnswersHeading)}" }
                for (index, answer) in check.personal_answers.iter().enumerate() {
                    div { key: "{index}",
                        p { "{answer.question.clone().unwrap_or_else(|| t.get(Msg::QuestionUnavailable).into_owned())}" }
                        p { "{answer.answer.clone().unwrap_or_else(|| t.get(Msg::Unanswered).into_owned())}" }
                        for (position, mark) in answer.marks.iter().enumerate() {
                            div { key: "{position}",
                                p { "{mark.misunderstanding}" }
                                p { "{t.get(mark_text(mark.mark))}" }
                            }
                        }
                    }
                }
                if any_disagreement {
                    p { "{t.get(Msg::DisagreementNoHold)}" }
                }
            }
        }
    }
}

#[component]
fn StanceRecord(stance: StanceWire) -> Element {
    let t = use_text();
    let position = match StanceKind::of_wire(&stance.position) {
        StanceKind::Support => Msg::StanceSupport,
        StanceKind::Oppose => Msg::StanceOppose,
        StanceKind::Undecided => Msg::StanceUndecided,
    };
    let audience = if stance.audience == crate::machine_text::STANCE_ONLY_ME {
        Msg::AudienceOnlyMe
    } else {
        Msg::AudienceTopicMembers
    };
    let position = t.get(position).into_owned();
    let meta = t.get(Msg::StanceMeta {
        audience: t.get(audience).into_owned(),
        version: stance.topic_version,
        at: utc(stance.recorded_at_micros, &t),
    });
    rsx! {
        article {
            id: crate::form::record_anchor("stance", &stance.stance_id),
            class: "alignment-record__entry",
            tabindex: "-1",
            p { "{stance.member}: {position}" }
            p { "{stance.reason}" }
            p { "{meta}" }
        }
    }
}

/// The text shown for one mark on a recorded check.
fn mark_text(mark: MisunderstandingMarkWire) -> Msg {
    match mark {
        MisunderstandingMarkWire::Unmarked => Msg::MarkNone,
        MisunderstandingMarkWire::Understood => Msg::MarkedUnderstood,
        MisunderstandingMarkWire::Disagree => Msg::MarkedDisagree,
    }
}

/// S-07: the viewer's own private key-question set and its standing. Only the
/// viewer's own read ever contains it.
#[component]
fn PrivateKeyQuestions(
    set: PersonalKeyQuestionSetWire,
    topic_version: u64,
    latest_check_current: bool,
) -> Element {
    let t = use_text();
    rsx! {
        div {
            id: "private-key-questions",
            "data-component": "private-key-questions",
            class: "alignment-record__entry",
            h4 { "{t.get(Msg::PrivateQuestionsHeading)}" }
            p { "{t.get(Msg::PrivateQuestionsOnly)}" }
            if set.status == PersonalSetStatusWire::Current {
                p { {t.get(Msg::PrivateSetSource { version: set.topic_version, check: set.source_check }).into_owned()} }
                ol { class: "alignment-record__list",
                    for question in set.questions.iter() {
                        li { key: "{question.question_id}",
                            p { class: "alignment-record__text", "{question.question}" }
                            p {
                                if question.edited {
                                    "{t.get(Msg::PrivateEditedByYou)}"
                                } else {
                                    "{t.get(Msg::AiGeneratedMarker)}"
                                }
                            }
                            for (index, text) in question.misunderstandings.iter().enumerate() {
                                p { key: "{index}", class: "alignment-record__text",
                                    {t.get(Msg::PossibleMisunderstanding { marker: t.get(Msg::AiGeneratedMarker).into_owned(), text: text.clone() }).into_owned()}
                                }
                            }
                        }
                    }
                }
                p { "{t.get(Msg::PrivateAnswerHelp)}" }
                if !set.included_in_latest_check && latest_check_current {
                    p { "{t.get(Msg::PrivateNotInLatest)}" }
                }
            } else if set.status == PersonalSetStatusWire::Superseded {
                p { {t.get(Msg::PrivateSuperseded { set_version: set.topic_version, current: topic_version, check: set.source_check }).into_owned()} }
            } else if set.status == PersonalSetStatusWire::Stale {
                p { "{t.get(Msg::PrivateStale)}" }
            } else {
                p { "{t.get(Msg::PrivateRevoked)}" }
            }
        }
    }
}

fn invalidation_text(
    change: &ideapot_wire::understanding::AlignmentInvalidationWire,
    t: Text,
) -> String {
    let title = change.material_title.clone();
    let reason = change.reason.clone();
    let msg = match change.cause.as_ref().map(|cause| cause.kind.as_str()) {
        Some(crate::machine_text::CAUSE_MATERIAL_WITHDRAWN) => Msg::InvalidationWithdrawn {
            title,
            version: change.topic_version,
            reason,
        },
        Some(crate::machine_text::CAUSE_MATERIAL_ACCESS_LOST) => Msg::InvalidationAccessLost {
            title,
            version: change.topic_version,
            reason,
        },
        _ => Msg::InvalidationChanged {
            title,
            from: change.previous_version,
            to: change.version,
            version: change.topic_version,
            reason,
        },
    };
    t.get(msg).into_owned()
}
#[cfg(all(test, feature = "server"))]
mod withdrawal_tests {
    use super::*;
    use ideapot_kernel::Uuid;
    use ideapot_wire::UiLocale;
    #[test]
    fn source_causes_do_not_render_as_version_changes() {
        use ideapot_wire::{
            understanding::AlignmentInvalidationWire,
            workbench::{ChangeCauseWire, ChangeTargetWire},
        };
        let mut change = AlignmentInvalidationWire {
            topic_version: 4,
            material_id: Uuid::from_u128(1),
            material_title: "Memo".into(),
            previous_version: 0,
            version: 1,
            reason: "Gone".into(),
            cause: None,
        };
        for (kind, text) in [
            ("MaterialWithdrawn", "was withdrawn"),
            ("MaterialAccessLost", "has an unavailable original location"),
        ] {
            change.cause = Some(ChangeCauseWire {
                kind: kind.into(),
                target: ChangeTargetWire::Material {
                    id: change.material_id,
                },
                event_id: Uuid::from_u128(2),
            });
            let rendered = invalidation_text(&change, Text::new(UiLocale::En));
            assert!(rendered.contains(text));
            assert!(rendered.contains("Reason: Gone"));
            assert!(!rendered.contains("changed from"));
        }
    }
    #[test]
    fn claim_correction_renders_a_generic_context_change_without_fake_material() {
        let check = AlignmentCheckWire {
            alignment_id: Uuid::from_u128(1),
            topic_version: 3,
            answers: vec![],
            reason: "Checked previous context".into(),
            outcome: "Aligned".into(),
            recorded_at_micros: 0,
            invalidation: None,
            context_changed: true,
            invalidation_reasons: vec![],
            personal_answers: Vec::new(),
        };
        let mut vdom = VirtualDom::new_with_props(
            CheckRecord,
            CheckRecordProps {
                check,
                latest: false,
            },
        );
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        assert!(html.contains("Topic context changed"));
        assert!(!html.contains("material"));
        assert!(!html.contains("changed from v"));
    }

    fn render_check(check: AlignmentCheckWire) -> String {
        let mut vdom = VirtualDom::new_with_props(
            CheckRecord,
            CheckRecordProps {
                check,
                latest: false,
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn check_with_reasons(reasons: Vec<String>) -> AlignmentCheckWire {
        AlignmentCheckWire {
            alignment_id: Uuid::from_u128(1),
            topic_version: 3,
            answers: vec![],
            reason: "Checked previous context".into(),
            outcome: "Aligned".into(),
            recorded_at_micros: 0,
            invalidation: None,
            context_changed: true,
            invalidation_reasons: reasons,
            personal_answers: Vec::new(),
        }
    }

    #[test]
    fn claim_and_invariant_reasons_render_without_material_invalidation() {
        for reason in [
            "A claim was corrected after an objection: “Pilot is safe” Fact → Uncertainty",
            "Invariant “Keep the audit trail” was revised to v2",
        ] {
            let html = render_check(check_with_reasons(vec![reason.into()]));
            assert!(html.contains(reason));
            assert!(!html.contains("Topic context changed"));
            assert!(!html.contains("Invalidated at Topic"));
            assert!(!html.contains("changed from v"));
        }
    }

    #[test]
    fn multiple_invalidation_reasons_render_once_in_order() {
        let claim = "A claim was corrected after an objection: “Pilot is safe” Fact → Uncertainty";
        let invariant = "Invariant “Keep the audit trail” was revised to v2";
        let html = render_check(check_with_reasons(vec![claim.into(), invariant.into()]));
        assert!(html.find(claim).unwrap() < html.find(invariant).unwrap());
        assert_eq!(html.matches(claim).count(), 1);
        assert_eq!(html.matches(invariant).count(), 1);
        assert!(!html.contains("Topic context changed"));
    }

    #[test]
    fn material_invalidation_keeps_its_topic_version_marker_with_or_without_reasons() {
        for reasons in [vec![], vec!["“Memo” changed from v1 to v2".to_owned()]] {
            let mut check = check_with_reasons(reasons);
            check.invalidation = Some(AlignmentInvalidationWire {
                topic_version: 4,
                material_id: Uuid::from_u128(2),
                material_title: "Memo".into(),
                previous_version: 1,
                version: 2,
                reason: "Corrected evidence".into(),
                cause: None,
            });
            let html = render_check(check);
            assert!(html.contains("Invalidated at Topic v4"));
            assert!(html.contains("No longer current: “Memo” changed from v1 to v2 at Topic v4. Reason: Corrected evidence."));
        }
    }

    #[test]
    fn the_impact_review_link_follows_any_shown_change_reason() {
        assert!(check_has_change_reason(&check_with_reasons(Vec::new())));
        let mut quiet =
            check_with_reasons(vec!["Invariant “Keep evidence” was revised to v2".into()]);
        assert!(check_has_change_reason(&quiet));
        quiet.invalidation_reasons.clear();
        quiet.context_changed = false;
        assert!(!check_has_change_reason(&quiet));
        quiet.invalidation = Some(AlignmentInvalidationWire {
            topic_version: 4,
            material_id: Uuid::from_u128(2),
            material_title: "Memo".into(),
            previous_version: 1,
            version: 2,
            reason: "Corrected evidence".into(),
            cause: None,
        });
        assert!(check_has_change_reason(&quiet));
    }

    #[test]
    fn legacy_material_message_is_preserved_before_a_later_specific_reason() {
        let later = "Invariant “Keep evidence” was revised to v2";
        let mut check = check_with_reasons(vec![later.into()]);
        check.invalidation = Some(AlignmentInvalidationWire {
            topic_version: 4,
            material_id: Uuid::from_u128(2),
            material_title: "Legacy memo".into(),
            previous_version: 1,
            version: 2,
            reason: "Legacy correction".into(),
            cause: None,
        });
        let html = render_check(check);
        let legacy = "No longer current: “Legacy memo” changed from v1 to v2 at Topic v4. Reason: Legacy correction.";
        assert!(html.contains(legacy));
        assert!(html.contains(later));
        assert!(html.find(legacy).unwrap() < html.find(later).unwrap());
        assert_eq!(html.matches(legacy).count(), 1);
    }
}

#[cfg(all(test, feature = "server"))]
mod private_key_question_tests {
    use super::*;
    use crate::form::Issues;
    use crate::understanding_forms::{CheckDraft, CheckFormView};
    use ideapot_kernel::Uuid;

    const Q1: &str = "Owner edited question about the pilot scope";
    const Q2: &str = "Which record would most change your understanding";
    const P1: &str = "The records do not show operating cost as settled";
    const P2A: &str = "The records describe the pilot as limited to two teams";
    const P2B: &str = "No record gives a final rollout date";

    /// Every phrase S-07 adds for private key questions; a viewer without a set
    /// sees none of them.
    const PRIVATE_PHRASES: &[&str] = &[
        "private-key-questions",
        "Your private key questions",
        "Only you can see these questions",
        "breadth and depth check",
        "Edited by you from an AI proposal",
        "생성된 내용(검증 아님)",
        "Possible misunderstanding",
        "Answer each question and mark each possible misunderstanding",
        "Your latest understanding check does not include these questions",
        "only you can see these",
        "I understand",
        "I disagree or have an objection",
        "Disagreeing is recorded only in your private check",
        "Private key questions",
        "Question no longer available",
        "You marked",
        "Not marked",
        "Disagreement you marked does not hold your alignment.",
        "type=\"radio\"",
    ];

    fn render<P: Clone + 'static>(root: fn(P) -> Element, props: P) -> String {
        let mut vdom = VirtualDom::new_with_props(root, props);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn assert_in_order(html: &str, texts: &[&str]) {
        let positions: Vec<usize> = texts
            .iter()
            .map(|text| html.find(text).unwrap_or_else(|| panic!("{text}\n{html}")))
            .collect();
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "{positions:?}\n{html}"
        );
    }

    fn set(status: PersonalSetStatusWire, included: bool) -> PersonalKeyQuestionSetWire {
        PersonalKeyQuestionSetWire {
            set_id: Uuid::from_u128(50),
            topic_version: 5,
            status,
            source_check: 2,
            adopted_at_micros: 0,
            included_in_latest_check: included,
            questions: vec![
                PersonalKeyQuestionWire {
                    question_id: Uuid::from_u128(61),
                    question: Q1.into(),
                    edited: true,
                    misunderstandings: vec![P1.into()],
                },
                PersonalKeyQuestionWire {
                    question_id: Uuid::from_u128(62),
                    question: Q2.into(),
                    edited: false,
                    misunderstandings: vec![P2A.into(), P2B.into()],
                },
            ],
        }
    }

    fn render_set(
        set: PersonalKeyQuestionSetWire,
        topic_version: u64,
        latest_current: bool,
    ) -> String {
        render(
            PrivateKeyQuestions,
            PrivateKeyQuestionsProps {
                set,
                topic_version,
                latest_check_current: latest_current,
            },
        )
    }

    const REMINDER: &str = "Your latest understanding check does not include these questions. Check your understanding again to include them.";

    #[test]
    fn current_set_lists_each_question_with_its_label_and_points() {
        let html = render_set(set(PersonalSetStatusWire::Current, true), 5, true);
        assert!(html.contains("id=\"private-key-questions\""), "{html}");
        assert!(html.contains("data-component=\"private-key-questions\""));
        assert_in_order(
            &html,
            &[
                "<h4>Your private key questions</h4>",
                "Only you can see these questions, your answers and that you have them.",
                "For Topic v5, from your breadth and depth check 2.",
                "<ol",
                Q1,
                "Edited by you from an AI proposal",
                format!("Possible misunderstanding — 생성된 내용(검증 아님): {P1}").as_str(),
                Q2,
                "생성된 내용(검증 아님)</p>",
                format!("Possible misunderstanding — 생성된 내용(검증 아님): {P2A}").as_str(),
                format!("Possible misunderstanding — 생성된 내용(검증 아님): {P2B}").as_str(),
                "Answer each question and mark each possible misunderstanding to align. Marking a point as disagreement does not hold your alignment.",
            ],
        );
        assert_eq!(html.matches("Edited by you from an AI proposal").count(), 1);
        assert!(!html.contains(REMINDER));
        assert!(!html.contains("<article"));
        assert!(
            !html.contains("role="),
            "no live region without a user action"
        );
        assert!(!html.contains("not required now"));
    }

    #[test]
    fn reminder_appears_only_when_the_latest_current_check_lacks_the_set() {
        for (included, latest_current, shown) in [
            (false, true, true),
            (true, true, false),
            (false, false, false),
            (true, false, false),
        ] {
            let html = render_set(
                set(PersonalSetStatusWire::Current, included),
                5,
                latest_current,
            );
            assert_eq!(
                html.contains(REMINDER),
                shown,
                "{included} {latest_current}\n{html}"
            );
        }
    }

    #[test]
    fn sets_that_are_not_current_say_why_and_show_no_question_text() {
        for (status, line) in [
            (
                PersonalSetStatusWire::Superseded,
                "Your private key questions were for Topic v5; the topic is now at v7. They are not required now. Review the proposals in your breadth and depth check 2 to use them at Topic v7.",
            ),
            (
                PersonalSetStatusWire::Stale,
                "Your private key questions are out of date because evidence they used changed. They are not required now. Run a new breadth and depth check for current questions.",
            ),
            (
                PersonalSetStatusWire::Revoked,
                "Your private key questions are no longer available because access to a source they used changed. They are not required now.",
            ),
        ] {
            // Even if a set arrived with question text, only a current set shows it.
            let html = render_set(set(status, false), 7, true);
            assert!(html.contains(line), "{status:?}\n{html}");
            assert!(html.contains("<h4>Your private key questions</h4>"));
            assert!(
                html.contains("Only you can see these questions, your answers and that you have them.")
            );
            for absent in [
                Q1,
                Q2,
                P1,
                P2A,
                P2B,
                "<ol",
                "For Topic v",
                "Edited by you",
                "생성된 내용",
                "Answer each question",
                REMINDER,
            ] {
                assert!(!html.contains(absent), "{status:?}: {absent}\n{html}");
            }
            assert!(!html.contains("role="));
        }
    }

    fn check(personal_answers: Vec<PersonalKeyQuestionAnswerWire>) -> AlignmentCheckWire {
        AlignmentCheckWire {
            alignment_id: Uuid::from_u128(1),
            topic_version: 3,
            answers: vec![
                KeyQuestionAnswerWire {
                    question_id: Uuid::from_u128(2),
                    question: "Shared question".into(),
                    answer: Some("Shared answer".into()),
                    meaning_unclear: false,
                },
                KeyQuestionAnswerWire {
                    question_id: Uuid::from_u128(3),
                    question: "Unanswered shared question".into(),
                    answer: None,
                    meaning_unclear: false,
                },
            ],
            reason: "My reason".into(),
            outcome: "Held".into(),
            recorded_at_micros: 0,
            invalidation: None,
            context_changed: false,
            invalidation_reasons: Vec::new(),
            personal_answers,
        }
    }

    fn answer(
        question: Option<&str>,
        text: Option<&str>,
        marks: &[(&str, MisunderstandingMarkWire)],
    ) -> PersonalKeyQuestionAnswerWire {
        PersonalKeyQuestionAnswerWire {
            question: question.map(str::to_owned),
            answer: text.map(str::to_owned),
            marks: marks
                .iter()
                .map(|(misunderstanding, mark)| PersonalMarkWire {
                    misunderstanding: (*misunderstanding).to_owned(),
                    mark: *mark,
                })
                .collect(),
        }
    }

    fn render_check(check: AlignmentCheckWire) -> String {
        render(
            CheckRecord,
            CheckRecordProps {
                check,
                latest: false,
            },
        )
    }

    const ONE_HELD: &str =
        "Not aligned yet at Topic v3: 1 key question(s) unanswered or marked as not understood.";

    #[test]
    fn a_check_without_private_answers_renders_as_before_and_private_answers_only_append() {
        use MisunderstandingMarkWire::Understood;
        let without = render_check(check(Vec::new()));
        assert!(without.contains(ONE_HELD), "{without}");
        for phrase in PRIVATE_PHRASES {
            assert!(!without.contains(phrase), "{phrase}\n{without}");
        }
        // Resolved private answers neither change the held count nor anything
        // before them; they are a block at the end of the record.
        let with = render_check(check(vec![answer(
            Some(Q1),
            Some("My private answer"),
            &[(P1, Understood)],
        )]));
        let prefix = without
            .strip_suffix("</article>")
            .unwrap_or_else(|| panic!("{without}"));
        assert!(with.starts_with(prefix), "{without}\n{with}");
        assert!(with.contains(ONE_HELD));
        assert_in_order(
            &with,
            &[
                "Private key questions (only you can see these)",
                Q1,
                "My private answer",
                P1,
                "You marked: I understand",
            ],
        );
        assert!(!with.contains("Disagreement you marked"));
        assert!(!with.contains("Not marked"));
    }

    #[test]
    fn unanswered_or_unmarked_private_questions_add_to_the_held_count() {
        use MisunderstandingMarkWire::{Disagree, Understood, Unmarked};
        let html = render_check(check(vec![
            // Resolved, by disagreement: not counted.
            answer(Some(Q1), Some("Answered"), &[(P1, Disagree)]),
            // Unanswered: counted once.
            answer(Some(Q2), None, &[(P2A, Understood), (P2B, Understood)]),
            // Answered with an unmarked point, after a revoked source: counted once.
            answer(
                None,
                Some("Kept answer"),
                &[(P2B, Unmarked), (P2A, Unmarked)],
            ),
        ]));
        assert!(
            html.contains("Not aligned yet at Topic v3: 3 key question(s) unanswered or marked as not understood."),
            "{html}"
        );
        assert_in_order(
            &html,
            &[
                "Private key questions (only you can see these)",
                Q1,
                "Answered",
                P1,
                "You marked: I disagree or have an objection",
                format!("<p>{Q2}</p><p>Unanswered</p>").as_str(),
                "You marked: I understand",
                "Question no longer available",
                "Kept answer",
                "Not marked",
                "Disagreement you marked does not hold your alignment.",
            ],
        );
        assert_eq!(html.matches("Not marked").count(), 2);
        assert_eq!(
            html.matches("Disagreement you marked does not hold your alignment.")
                .count(),
            1
        );
    }

    #[test]
    fn the_disagreement_line_needs_a_disagree_mark() {
        use MisunderstandingMarkWire::{Disagree, Understood, Unmarked};
        for (marks, shown) in [
            (vec![(P1, Understood)], false),
            (vec![(P1, Unmarked)], false),
            (vec![(P1, Understood), (P2A, Disagree)], true),
        ] {
            let mut aligned = check(vec![answer(Some(Q1), Some("A"), &marks)]);
            aligned.answers.truncate(1);
            aligned.outcome = "Aligned".into();
            let html = render_check(aligned);
            assert!(html.contains("Aligned at Topic v3."));
            assert_eq!(
                html.contains("Disagreement you marked does not hold your alignment."),
                shown,
                "{html}"
            );
        }
    }

    #[derive(Clone, PartialEq, Props)]
    struct FormHarnessProps {
        questions: Vec<KeyQuestionWire>,
        personal: Option<PersonalKeyQuestionSetWire>,
    }

    #[component]
    fn FormHarness(props: FormHarnessProps) -> Element {
        let data = TopicUnderstandingWire {
            schema_version: 1,
            topic_id: Uuid::from_u128(9),
            topic_version: 5,
            read_at_micros: 0,
            key_questions: props.questions,
            my_checks: vec![],
            my_stances: vec![],
            shared_stances: vec![],
            my_key_questions: props.personal,
        };
        rsx! {
            CheckFormView {
                base: "check-understanding",
                data: Rc::new(data),
                draft: CheckDraft::default(),
                issues: Issues::none(),
                status: None,
                busy: false,
            }
        }
    }

    fn topic_question() -> KeyQuestionWire {
        KeyQuestionWire {
            question_id: Uuid::from_u128(70),
            question: "Shared question".into(),
            posed_by: "junho".into(),
            posed_at_micros: 0,
        }
    }

    #[test]
    fn check_form_with_a_current_set_asks_every_question_and_point_with_no_default_mark() {
        let html = render(
            FormHarness,
            FormHarnessProps {
                questions: vec![topic_question()],
                personal: Some(set(PersonalSetStatusWire::Current, false)),
            },
        );
        assert_in_order(
            &html,
            &[
                ">Shared question</label>",
                ">Your private key questions (only you can see these)</legend>",
                format!(">{Q1}</label>").as_str(),
                format!(">{P1}</legend>").as_str(),
                format!("aria-label=\"I understand: {P1}\"").as_str(),
                format!("aria-label=\"I disagree or have an objection: {P1}\"").as_str(),
                format!(">{Q2}</label>").as_str(),
                format!(">{P2A}</legend>").as_str(),
                format!("aria-label=\"I understand: {P2A}\"").as_str(),
                format!("aria-label=\"I disagree or have an objection: {P2A}\"").as_str(),
                format!(">{P2B}</legend>").as_str(),
                format!("aria-label=\"I understand: {P2B}\"").as_str(),
                format!("aria-label=\"I disagree or have an objection: {P2B}\"").as_str(),
                "Disagreeing is recorded only in your private check. To tell other members, raise an objection or record your stance.",
                "Reason",
            ],
        );
        assert_eq!(html.matches("type=\"radio\"").count(), 6);
        // No point starts marked: an unmarked point is unresolved.
        assert!(!html.contains("checked"), "{html}");
        // The pager of three questions has the status line and its group; no
        // control of the form carries a role of its own.
        let controls = html
            .replace(" role=\"status\"", "")
            .replace(" role=\"group\"", "");
        assert!(!controls.contains("role="), "{html}");
        assert!(html.contains("Question 1 of 3"), "{html}");
    }

    #[test]
    fn a_viewer_without_a_set_sees_no_private_key_question_text() {
        // The S-07 parts that render for a viewer whose read has no set: the
        // check form without private questions and a check without private
        // answers.
        let form = render(
            FormHarness,
            FormHarnessProps {
                questions: vec![topic_question()],
                personal: None,
            },
        );
        assert!(form.contains(">Shared question</label>"), "{form}");
        assert!(form.contains("I don&#39;t understand this question"));
        let record = render_check(check(Vec::new()));
        for html in [form, record] {
            for phrase in PRIVATE_PHRASES {
                assert!(!html.contains(phrase), "{phrase}\n{html}");
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod screen_tests {
    use super::*;
    use crate::form::tests::fixtures;
    use crate::member_states::tests::{agreement, check, decision, member, stance, understanding};
    use ideapot_wire::agreement::{DecisionUnderstandingWire, TopicAgreementWire};
    use ideapot_wire::UiLocale;

    #[derive(Clone, PartialEq)]
    struct Shown {
        understanding: TopicUnderstandingWire,
        agreement: Option<TopicAgreementWire>,
        locale: UiLocale,
    }

    #[component]
    fn Harness(shown: Shown) -> Element {
        use_context_provider(|| shown.locale);
        let workbench = fixtures::topic_data(vec![]);
        crate::test_support::provide_frame_reads(
            &workbench,
            Some(shown.understanding.clone()),
            shown.agreement.clone(),
        );
        rsx! { TopicUnderstanding {} }
    }

    fn render(shown: Shown) -> String {
        let mut vdom = VirtualDom::new_with_props(Harness, HarnessProps { shown });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    /// The viewer is `owner`; `observer` is the other related member. The
    /// owner has an aligned check at the current version, no stance.
    fn shown(locale: UiLocale) -> Shown {
        let mut mine = understanding();
        mine.topic_version = 3;
        mine.key_questions = vec![KeyQuestionWire {
            question_id: id(5),
            question: "Which scope?".into(),
            posed_by: "owner".into(),
            posed_at_micros: 0,
        }];
        mine.my_checks = vec![check("Aligned", 3)];
        let mut together = agreement(vec![member("owner", true), member("observer", false)]);
        together.decision = Some(decision());
        Shown {
            understanding: mine,
            agreement: Some(together),
            locale,
        }
    }

    fn at(html: &str, needle: &str) -> usize {
        html.find(needle)
            .unwrap_or_else(|| panic!("{needle:?} missing in {html}"))
    }

    #[derive(Clone, PartialEq)]
    struct Slot {
        agreement: Option<TopicAgreementWire>,
        failed: bool,
    }

    #[component]
    fn SlotHarness(slot: Slot) -> Element {
        use_context_provider(|| UiLocale::En);
        let workbench = fixtures::topic_data(vec![]);
        crate::test_support::provide_frame_reads(&workbench, None, None);
        let read = Rc::new(crate::topic_frame::PanelSnapshot {
            data: Rc::new(shown(UiLocale::En).understanding),
            cursor: "c1".into(),
            minimum: None,
            reload: 0,
        });
        rsx! {
            UnderstandingBody {
                read,
                agreement: slot.agreement.map(|data| {
                    Rc::new(crate::topic_frame::PanelSnapshot {
                        data: Rc::new(data),
                        cursor: "c1".into(),
                        minimum: None,
                        reload: 0,
                    })
                }),
                agreement_failed: slot.failed,
            }
        }
    }

    fn render_slot(slot: Slot) -> String {
        let mut vdom = VirtualDom::new_with_props(SlotHarness, SlotHarnessProps { slot });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn the_decision_slot_says_loading_failed_or_shows_the_table() {
        let loading = render_slot(Slot {
            agreement: None,
            failed: false,
        });
        assert!(loading.contains("Loading decision…"), "{loading}");
        assert!(
            !loading.contains("The decision could not be loaded."),
            "{loading}"
        );
        let failed = render_slot(Slot {
            agreement: None,
            failed: true,
        });
        assert!(
            failed.contains("The decision could not be loaded."),
            "{failed}"
        );
        assert!(
            failed.contains("id=\"understanding-decision-load-failed\""),
            "{failed}"
        );
        assert!(!failed.contains("Loading decision…"), "{failed}");
        let loaded = render_slot(Slot {
            agreement: shown(UiLocale::En).agreement,
            failed: true,
        });
        assert!(loaded.contains("class=\"member-states\""), "{loaded}");
        assert!(
            !loaded.contains("The decision could not be loaded."),
            "{loaded}"
        );
        assert!(!loaded.contains("Loading decision…"), "{loaded}");
    }

    #[test]
    fn the_understanding_screen_shows_the_member_table_and_visibility_panel() {
        let html = render(shown(UiLocale::En));
        assert!(
            html.contains("data-component=\"alignment-record\""),
            "{html}"
        );
        assert!(html.contains("data-topic-version=\"3\""), "{html}");
        // The order: the table, who can see what, key questions, own
        // understanding, own stance, the stances shared with the viewer.
        let order = [
            at(&html, "class=\"member-states\""),
            at(&html, "class=\"limit-line\""),
            at(&html, "Each column is its own record"),
            at(&html, "data-component=\"permission-panel\""),
            at(&html, "id=\"key-questions-heading\""),
            at(&html, "id=\"your-understanding-heading\""),
            at(&html, "id=\"your-stance-heading\""),
            at(&html, "id=\"shared-stances\""),
        ];
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
        // The viewer's row: aligned, no stance, no statement; the other
        // member's alignment is a limit, with the one count line.
        assert!(
            html.contains("data-state=\"aligned\">Aligned at Topic v3<"),
            "{html}"
        );
        assert!(
            html.contains("data-state=\"none\">No stance recorded<"),
            "{html}"
        );
        assert!(
            html.contains("data-state=\"limit\">Not shared with you<"),
            "{html}"
        );
        assert!(
            html.contains("data-state=\"none-shared\">No stance shared with you<"),
            "{html}"
        );
        assert!(html.contains("1 member&#39;s understanding cannot be confirmed with your access — a limit of confirmation, not missing understanding."), "{html}");
        assert_eq!(html.matches("class=\"limit-line\"").count(), 1);
        // Who can see what: the four rows.
        for text in [
            "Who can see what",
            "Every topic member.",
            "Only you, including that you have them.",
            "The audience you choose for each stance: only you, or every topic member.",
            "Related members of the decision see each statement; its reason only as you choose.",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        // The five repeated notices the table and the panel replaced.
        for gone in [
            "Only you can see your understanding checks.",
            "An understanding check is not agreement with any decision.",
            "Recorded separately from your understanding check; not agreement with a decision.",
            "Visible to all topic members. Every key question must be answered for alignment.",
            "Reload understanding",
            "Read at ",
        ] {
            assert!(!html.contains(gone), "{gone}: {html}");
        }
        // Positive control: the same check finds them in markup that has the
        // legacy button and the read time line.
        assert_eq!(
            crate::member_states::tests::present(
                &crate::member_states::tests::legacy_markup(),
                &["Reload understanding", "Read at "],
            ),
            ["Reload understanding", "Read at "]
        );
        // Its three forms open from their buttons; the stance form has its
        // own permission-panel with the sharing default.
        for opener in [
            "id=\"add-key-question-toggle\"",
            "id=\"check-understanding-toggle\"",
            "id=\"record-stance-toggle\"",
        ] {
            assert!(html.contains(opener), "{opener}: {html}");
        }
        assert!(html.contains("id=\"record-stance-permission\""), "{html}");
        // Until the sharing policy is read its row says so.
        assert!(html.contains("Loading sharing default…"), "{html}");
    }

    #[test]
    fn the_table_waits_for_the_decision_read_and_says_so() {
        let mut waiting = shown(UiLocale::En);
        waiting.agreement = None;
        let html = render(waiting);
        assert!(!html.contains("member-states"), "{html}");
        assert!(html.contains("Loading decision…"), "{html}");
        // The rest of the screen is there without it.
        assert!(html.contains("id=\"your-stance-heading\""), "{html}");
    }

    #[test]
    fn the_screen_opens_with_the_members_summary_and_first_action() {
        // Aligned at the current version, the decision offering a statement:
        // the summary says so with the record's words and leads on to the
        // statement; the member table, the records and the forms follow.
        let html = render(shown(UiLocale::En));
        let order = [
            at(&html, "id=\"understanding-summary\""),
            at(&html, ">Where you stand<"),
            at(&html, "Aligned at Topic v3."),
            at(&html, "id=\"understanding-next-action\""),
            at(&html, "class=\"member-states\""),
            at(&html, "id=\"key-questions-heading\""),
            at(&html, "id=\"your-understanding-heading\""),
        ];
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
        let action = &html[at(&html, "<a id=\"understanding-next-action\"")..];
        let action = &action[..at(action, "</a>")];
        assert!(action.contains("/decision\""), "{action}");
        assert!(action.ends_with(">Record your statement"), "{action}");
        // The same sentence is still in the record below the table.
        assert_eq!(html.matches("Aligned at Topic v3.").count(), 2, "{html}");

        // Not aligned at the current version: check first.
        for checks in [vec![check("Held", 3)], vec![check("Aligned", 2)], vec![]] {
            let mut data = shown(UiLocale::En);
            data.understanding.my_checks = checks.clone();
            let html = render(data);
            let summary = &html
                [at(&html, "id=\"understanding-summary\"")..at(&html, "class=\"member-states\"")];
            let action = &summary[at(summary, "<a id=\"understanding-next-action\"")..];
            assert!(action.contains("/understanding\""), "{checks:?}: {action}");
            assert!(
                action.contains(">Check your understanding at Topic v3</a>"),
                "{checks:?}: {action}"
            );
            assert!(!summary.contains("Record your statement"), "{summary}");
            if checks.is_empty() {
                assert!(
                    summary.contains("You have not checked your understanding yet."),
                    "{summary}"
                );
            }
        }
        // Held keeps the record's own words, with its count.
        let mut held = shown(UiLocale::En);
        held.understanding.my_checks = vec![check("Held", 3)];
        assert!(render(held).contains(
            "Not aligned yet at Topic v3: 0 key question(s) unanswered or marked as not understood."
        ));

        // Nothing to check against: add a key question first.
        let mut empty = shown(UiLocale::En);
        empty.understanding.key_questions = vec![];
        empty.understanding.my_checks = vec![];
        let html = render(empty);
        let summary =
            &html[at(&html, "id=\"understanding-summary\"")..at(&html, "class=\"member-states\"")];
        assert!(summary.contains(">Add a key question</a>"), "{summary}");
        assert!(
            !summary.contains("Check your understanding at"),
            "{summary}"
        );

        // Aligned, but the decision offers no statement to this viewer: the
        // summary says where the member stands and leads nowhere.
        let mut outside = shown(UiLocale::En);
        outside.agreement.as_mut().unwrap().viewer_related = false;
        let html = render(outside);
        assert!(html.contains("Aligned at Topic v3."), "{html}");
        assert!(!html.contains("understanding-next-action"), "{html}");

        // The viewer's summary in Korean is catalog text.
        let korean = render(shown(UiLocale::Ko));
        assert!(korean.contains("내 현재 상태"), "{korean}");
        assert!(!korean.contains("Where you stand"), "{korean}");
    }

    /// Whether `text` holds an identifier (8-4-4-4-12 hex groups).
    fn has_identifier(text: &str) -> bool {
        let bytes = text.as_bytes();
        let hex = |b: u8| b.is_ascii_hexdigit();
        let groups = [8_usize, 4, 4, 4, 12];
        (0..bytes.len()).any(|start| {
            let mut at = start;
            for (index, len) in groups.iter().enumerate() {
                if index > 0 {
                    if bytes.get(at) != Some(&b'-') {
                        return false;
                    }
                    at += 1;
                }
                if !bytes
                    .get(at..at + len)
                    .is_some_and(|run| run.iter().all(|b| hex(*b)))
                {
                    return false;
                }
                at += len;
            }
            true
        })
    }

    #[test]
    fn the_screen_never_carries_a_record_identifier() {
        // Positive control: the detector finds an identifier.
        assert!(has_identifier(&format!("x id=\"check-{}\"", id(7))));
        assert!(!has_identifier("check-000000000007"));
        // The screen with a key question, checks, own and shared stances,
        // and the check form's per-question controls draws none: the
        // records are named by their pseudonym.
        let mut data = shown(UiLocale::En);
        data.understanding.my_checks = vec![check("Aligned", 3), check("Held", 2)];
        data.understanding.my_stances = vec![stance("owner", "Support", "Holder", 4, 3)];
        data.understanding.shared_stances =
            vec![stance("observer", "Oppose", "TopicMembers", 6, 3)];
        let data_topic = data.understanding.topic_id;
        let html = render(data);
        assert!(html.contains("id=\"check-"), "{html}");
        assert!(
            html.contains("-answer-0\""),
            "the check form's controls are drawn: {html}"
        );
        // The topic's own id is in the links to its screens (as the
        // navigation's are); a record's is nowhere.
        let html = html.replace(&data_topic.to_string(), "topic");
        assert!(!has_identifier(&html), "{html}");
    }

    #[test]
    fn records_have_landing_ids() {
        let mut data = shown(UiLocale::En);
        data.understanding.my_checks = vec![check("Aligned", 3)];
        data.understanding.my_stances = vec![stance("owner", "Support", "Holder", 4, 3)];
        data.understanding.shared_stances =
            vec![stance("observer", "Oppose", "TopicMembers", 6, 3)];
        let html = render(data);
        let anchor = |kind: &str, record: Uuid| {
            format!("id=\"{}\"", crate::form::record_anchor(kind, &record))
        };
        assert!(html.contains(&anchor("key-question", id(5))), "{html}");
        assert!(html.contains(&anchor("check", id(7))), "{html}");
        // The latest check is marked, and only the latest.
        assert_eq!(html.matches("data-latest=\"true\"").count(), 1, "{html}");
        for (record, record_id) in [
            ("key-question", id(5)),
            ("check", id(7)),
            ("stance", id(104)),
        ] {
            let at = html.find(&anchor(record, record_id)).expect(record);
            let tag = &html[html[..at].rfind('<').unwrap()..];
            let tag = &tag[..tag.find('>').unwrap()];
            assert!(tag.contains("tabindex=\"-1\""), "{record}: {tag}");
        }
        // Own stance and shared stance are records with ids of their own.
        assert!(html.contains(&anchor("stance", id(104))), "{html}");
        assert!(html.contains(&anchor("stance", id(106))), "{html}");
        assert!(html.contains("observer: Oppose"), "{html}");
        assert!(
            html.contains("Stances shared by other members (1)"),
            "{html}"
        );
    }

    #[test]
    fn an_older_check_is_history_and_the_latest_says_when_it_is_not_current() {
        let mut data = shown(UiLocale::En);
        data.understanding.topic_version = 4;
        data.agreement.as_mut().unwrap().topic_version = 4;
        let mut latest = check("Aligned", 3);
        latest.alignment_id = id(8);
        data.understanding.my_checks = vec![latest, check("Held", 2)];
        let html = render(data);
        assert!(
            html.contains("Recorded for Topic v3; the topic is now at v4."),
            "{html}"
        );
        assert!(html.contains("id=\"understanding-history\""), "{html}");
        assert!(
            html.contains(
                "data-state=\"not-current\">Aligned at Topic v3; the topic is now at v4<"
            ),
            "{html}"
        );
    }

    #[test]
    fn the_understanding_screen_in_korean_is_catalog_text() {
        let html = render(shown(UiLocale::Ko));
        for text in [
            "구성원별 이해·입장·표명",
            "이해 정렬",
            "나에게 공유되지 않음",
            "각 열은 따로 기록됩니다.",
            "누가 무엇을 보나",
            "핵심 질문 더하기",
            "내 이해 확인하기",
            "내 입장 기록하기",
            "맥락 v3에서 정렬 확인됨",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        for english in [
            "Members&#39; understanding",
            "Who can see what",
            "Not shared with you",
            "Each column is its own record",
            "Add a key question",
            "Check your understanding",
            "Record your stance",
            "Aligned at Topic",
            "No stance recorded",
            "Key questions",
            "Your understanding",
        ] {
            assert!(!html.contains(english), "{english}: {html}");
        }
        // Positive control: the English render has what the Korean one lacks.
        let en = render(shown(UiLocale::En));
        assert!(en.contains("Who can see what") && en.contains("Add a key question"));
    }

    #[test]
    fn a_viewer_outside_the_decision_still_sees_the_screen_with_a_not_related_row() {
        let mut data = shown(UiLocale::En);
        let together = data.agreement.as_mut().unwrap();
        together.viewer_related = false;
        together.related_members = vec![
            {
                let mut other = member("owner", false);
                other.understanding = DecisionUnderstandingWire::NotVisible;
                other
            },
            member("observer", false),
        ];
        let html = render(data);
        assert!(html.contains("id=\"alignment-member-you\""), "{html}");
        assert!(
            html.contains("data-state=\"not-related\">Not related to this decision<"),
            "{html}"
        );
        assert_eq!(html.matches("class=\"limit-line\"").count(), 1, "{html}");
    }
}
