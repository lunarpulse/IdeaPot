// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-07 keeps private understanding and independently disclosed stance separate.
use crate::workbench::{submission_failure, utc, Choice, Fields, TextField};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::understanding::*;
use std::collections::BTreeMap;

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
    let actor_id = Uuid::parse_str(&actor.actor.id).map_err(|_| ServerFnError::new("not found"))?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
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
    let actor_id = Uuid::parse_str(&actor.actor.id).map_err(|_| ServerFnError::new("not found"))?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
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

#[component]
pub fn TopicUnderstanding(topic_id: String) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(
        Some(topic_id.clone()),
        &[
            ideapot_wire::ChangeKind::Topic,
            ideapot_wire::ChangeKind::Understanding,
            ideapot_wire::ChangeKind::AiSession,
        ],
    );
    let mut reload = use_signal(|| 0_u64);
    let mut snapshot = use_signal(|| None::<(TopicUnderstandingWire, String)>);
    let mut hydrated = use_signal(|| false);
    use_effect(move || hydrated.set(true));
    let mut resource = use_resource(use_reactive!(|topic_id| {
        let _ = reload();
        let minimum = minimum();
        async move {
            let result = crate::live_updates::read_reflected(|| {
                read_topic_understanding_reflected(topic_id.clone(), minimum.clone())
            })
            .await;
            if let Ok((_, cursor)) = &result {
                if minimum.is_some() {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            result
        }
    }));
    let response = resource.read();
    let denied = matches!(&*response, Some(Err(ServerFnError::ServerError { message, .. })) if message == "not found");
    if denied {
        if snapshot.peek().is_some() {
            snapshot.set(None);
        }
    } else if let Some(Ok(value)) = &*response {
        if snapshot.peek().as_ref() != Some(value) {
            snapshot.set(Some(value.clone()));
        }
    }
    let failed = matches!(&*response, Some(Err(_)));
    let loaded = snapshot();
    rsx! {
        section { id: "understanding", "data-component": "alignment-record", "data-hydrated": "{hydrated}", class: "mt-8 rounded border border-rule bg-surface-card p-5",
            h2 { class: "text-doc-h3", "Understanding and stance" }
            if denied { p { role: "alert", "Topic unavailable" } }
            else if let Some((data, cursor)) = loaded {
                div { "data-reflected-cursor": "{cursor}",
                    p { "Topic v{data.topic_version} · Read at {utc(data.read_at_micros)}" }
                    if failed { p { role: "alert", "Understanding updates could not be loaded. Your inputs are retained." } }
                    button { r#type: "button", onclick: move |_| { reload += 1; resource.restart(); }, "Reload understanding" }
                    h3 { class: "mt-5 font-semibold", "Key questions" }
                    if data.key_questions.is_empty() { p { "None yet" } }
                    for question in &data.key_questions { article { key: "{question.question_id}", p { "{question.question}" } p { "{question.posed_by} · {utc(question.posed_at_micros)}" } } }
                    UnderstandingForm { mode: "Add key question", topic_id: data.topic_id, viewed_version: data.topic_version, questions: data.key_questions.clone(), personal: None, reload_generation: reload(), oncommitted: move |_| resource.restart() }
                    h3 { class: "mt-5 font-semibold", "Your understanding" }
                    p { "Only you can see your understanding checks." }
                    p { "An understanding check is not agreement with any decision." }
                    if let Some(set) = &data.my_key_questions {
                        PrivateKeyQuestions {
                            set: set.clone(),
                            topic_version: data.topic_version,
                            latest_check_current: data.my_checks.first().is_some_and(|check| check.topic_version == data.topic_version),
                        }
                    }
                    UnderstandingForm { mode: "Check understanding", topic_id: data.topic_id, viewed_version: data.topic_version, questions: data.key_questions.clone(), personal: data.my_key_questions.clone().filter(|set| set.status == PersonalSetStatusWire::Current), reload_generation: reload(), oncommitted: move |_| resource.restart() }
                    if let Some(check) = data.my_checks.first() {
                        CheckRecord { check: check.clone() }
                        if check.invalidation.is_some() {
                            p { "Check your understanding again at Topic v{data.topic_version}; only this topic's key questions need re-checking." }
                        }
                        if check_has_change_reason(check) {
                            a { id: "understanding-impact-link", class: "block underline", href: "{crate::impact::impact_href(data.topic_id)}", "{crate::impact::REVIEW_IMPACT}" }
                        }
                        if check.topic_version != data.topic_version { p { "Recorded for Topic v{check.topic_version}; the topic is now at v{data.topic_version}." } }
                    } else { p { "None yet" } }
                    if data.my_checks.len() > 1 { details { summary { "Understanding history" } for check in data.my_checks.iter().skip(1) { CheckRecord { key: "{check.alignment_id}", check: check.clone() } } } }
                    h3 { class: "mt-5 font-semibold", "Your stance" }
                    p { "Recorded separately from your understanding check; not agreement with a decision." }
                    UnderstandingForm { mode: "Record stance", topic_id: data.topic_id, viewed_version: data.topic_version, questions: data.key_questions.clone(), personal: None, reload_generation: reload(), oncommitted: move |_| resource.restart() }
                    if let Some(stance) = data.my_stances.first() { p { "Current stance" } StanceRecord { stance: stance.clone() } } else { p { "None yet" } }
                    if data.my_stances.len() > 1 { details { summary { "Stance history" } for stance in data.my_stances.iter().skip(1) { StanceRecord { key: "{stance.stance_id}", stance: stance.clone() } } } }
                    h3 { class: "mt-5 font-semibold", "Stances shared by other members" }
                    if data.shared_stances.is_empty() { p { "None yet" } }
                    for stance in &data.shared_stances { StanceRecord { key: "{stance.stance_id}", stance: stance.clone() } }
                }
            } else if failed { p { role: "alert", "Understanding could not be loaded." } button { onclick: move |_| resource.restart(), "Retry understanding" } }
            else { p { role: "status", "Loading understanding…" } }
        }
    }
}
/// The latest check shows a "No longer current" or generic context-change
/// reason; S-09 lists what changed.
fn check_has_change_reason(check: &AlignmentCheckWire) -> bool {
    check.invalidation.is_some() || !check.invalidation_reasons.is_empty() || check.context_changed
}
#[component]
fn CheckRecord(check: AlignmentCheckWire) -> Element {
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
    rsx! { article { class: "mt-4 rounded border border-rule p-4",
        if check.outcome == "Aligned" { p { "Aligned at Topic v{check.topic_version}." } }
        else { p { "Alignment held at Topic v{check.topic_version}: {unresolved} key question(s) unanswered or unclear." } }
        if let Some(cause) = &check.invalidation {
            p { "Invalidated at Topic v{cause.topic_version}" }
            if check.invalidation_reasons.is_empty() || cause.cause.is_none() {
                p { role: "alert", "{invalidation_text(cause)}" }
            }
        }
        if !check.invalidation_reasons.is_empty() {
            for reason in &check.invalidation_reasons { p { role: "alert", "{reason}" } }
        } else if check.context_changed { p { "Topic context changed — review your understanding again." } }
        p { "{check.reason}" } p { "{utc(check.recorded_at_micros)}" }
        for answer in &check.answers { div { p { "{answer.question}" } p { "{answer.answer.as_deref().unwrap_or(\"Unanswered\")}" } if answer.meaning_unclear { p { "Meaning still unclear" } } } }
        if !check.personal_answers.is_empty() {
            p { class: "mt-3", "Private key questions (only you can see these)" }
            for (index, answer) in check.personal_answers.iter().enumerate() {
                div { key: "{index}",
                    p { "{answer.question.as_deref().unwrap_or(\"Question no longer available\")}" }
                    p { "{answer.answer.as_deref().unwrap_or(\"Unanswered\")}" }
                    for (position, mark) in answer.marks.iter().enumerate() {
                        div { key: "{position}",
                            p { "{mark.misunderstanding}" }
                            p { "{mark_text(mark.mark)}" }
                        }
                    }
                }
            }
            if check.personal_answers.iter().any(|answer| answer.marks.iter().any(|mark| mark.mark == MisunderstandingMarkWire::Disagree)) {
                p { "Disagreement you marked does not hold your alignment." }
            }
        }
    } }
}
#[component]
fn StanceRecord(stance: StanceWire) -> Element {
    let visibility = if stance.audience == "Holder" {
        "Only me"
    } else {
        "Topic members"
    };
    rsx! { article { class: "mt-4 rounded border border-rule p-4", p { "{stance.member}: {stance.position}" } p { "{stance.reason}" } p { "{visibility} · Topic v{stance.topic_version} · {utc(stance.recorded_at_micros)}" } } }
}

/// The text shown for one mark on a recorded check.
fn mark_text(mark: MisunderstandingMarkWire) -> &'static str {
    match mark {
        MisunderstandingMarkWire::Unmarked => "Not marked",
        MisunderstandingMarkWire::Understood => "You marked: I understand",
        MisunderstandingMarkWire::Disagree => "You marked: I disagree or have an objection",
    }
}

/// The request for the member's private answers: every question of the set,
/// every point with its mark (unmarked until the member chooses).
fn personal_request(
    set: &PersonalKeyQuestionSetWire,
    text: &BTreeMap<Uuid, String>,
    marks: &BTreeMap<(Uuid, usize), MisunderstandingMarkWire>,
) -> PersonalAnswersInputWire {
    PersonalAnswersInputWire {
        set_id: set.set_id,
        answers: set
            .questions
            .iter()
            .map(|question| PersonalAnswerInputWire {
                question_id: question.question_id,
                answer: text.get(&question.question_id).cloned().unwrap_or_default(),
                marks: (0..question.misunderstandings.len())
                    .map(|index| {
                        marks
                            .get(&(question.question_id, index))
                            .copied()
                            .unwrap_or(MisunderstandingMarkWire::Unmarked)
                    })
                    .collect(),
            })
            .collect(),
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
    rsx! {
        div { id: "private-key-questions", "data-component": "private-key-questions", class: "mt-4 rounded border border-rule p-4",
            h4 { "Your private key questions" }
            p { "Only you can see these questions, your answers and that you have them." }
            if set.status == PersonalSetStatusWire::Current {
                p { "For Topic v{set.topic_version}, from your breadth and depth check {set.source_check}." }
                ol { class: "mt-2 list-decimal pl-6",
                    for question in set.questions.iter() {
                        li { key: "{question.question_id}", class: "mt-2",
                            p { class: "whitespace-pre-wrap", "{question.question}" }
                            p { if question.edited { "Edited by you from an AI proposal" } else { "생성된 내용(검증 아님)" } }
                            for (index, text) in question.misunderstandings.iter().enumerate() {
                                p { key: "{index}", class: "whitespace-pre-wrap", "Possible misunderstanding — 생성된 내용(검증 아님): {text}" }
                            }
                        }
                    }
                }
                p { "Answer each question and mark each possible misunderstanding to align. Marking a point as disagreement does not hold your alignment." }
                if !set.included_in_latest_check && latest_check_current {
                    p { "Your latest understanding check does not include these questions. Check your understanding again to include them." }
                }
            } else if set.status == PersonalSetStatusWire::Superseded {
                p { "Your private key questions were for Topic v{set.topic_version}; the topic is now at v{topic_version}. They are not required now. Review the proposals in your breadth and depth check {set.source_check} to use them at Topic v{topic_version}." }
            } else if set.status == PersonalSetStatusWire::Stale {
                p { "Your private key questions are out of date because evidence they used changed. They are not required now. Run a new breadth and depth check for current questions." }
            } else {
                p { "Your private key questions are no longer available because access to a source they used changed. They are not required now." }
            }
        }
    }
}

/// Answers for the topic's key questions; blank answers are omitted unless the
/// meaning is marked unclear.
fn alignment_answers(
    questions: &[KeyQuestionWire],
    answers: &BTreeMap<Uuid, String>,
    unclear: &BTreeMap<Uuid, bool>,
) -> Vec<KeyQuestionAnswerInputWire> {
    questions
        .iter()
        .filter_map(|question| {
            let answer = answers.get(&question.question_id);
            let meaning_unclear = unclear.get(&question.question_id).copied().unwrap_or(false);
            (meaning_unclear || answer.is_some_and(|text| !text.trim().is_empty())).then(|| {
                KeyQuestionAnswerInputWire {
                    question_id: question.question_id,
                    answer: answer.cloned().unwrap_or_default(),
                    meaning_unclear,
                }
            })
        })
        .collect()
}

fn understanding_field_errors(mode: &str, fields: &Fields) -> Fields {
    let required: &[(&str, &str)] = match mode {
        "Add key question" => &[("Key question", "Enter a key question.")],
        "Check understanding" => &[("Reason", "Enter a reason.")],
        "Record stance" => &[
            ("Position", "Choose a position explicitly."),
            ("Visibility", "Choose visibility explicitly."),
            ("Reason", "Enter a reason."),
        ],
        _ => &[],
    };
    required
        .iter()
        .filter(|(field, _)| {
            fields
                .get(*field)
                .is_none_or(|value| value.trim().is_empty())
        })
        .map(|(field, message)| ((*field).into(), (*message).into()))
        .collect()
}

#[component]
fn UnderstandingForm(
    mode: &'static str,
    topic_id: Uuid,
    viewed_version: u64,
    questions: Vec<KeyQuestionWire>,
    personal: Option<PersonalKeyQuestionSetWire>,
    reload_generation: u64,
    oncommitted: EventHandler<()>,
) -> Element {
    let mut fields = use_signal(BTreeMap::<String, String>::new);
    let mut registration_generation = use_signal(|| 0_u64);
    let mut field_errors = use_signal(Fields::new);
    let mut answers = use_signal(BTreeMap::<Uuid, String>::new);
    let mut unclear = use_signal(BTreeMap::<Uuid, bool>::new);
    let mut personal_text = use_signal(BTreeMap::<Uuid, String>::new);
    let mut personal_marks = use_signal(BTreeMap::<(Uuid, usize), MisunderstandingMarkWire>::new);
    let mut draft_version = use_signal(|| None::<u64>);
    let mut retry = use_signal(|| None::<UnderstandingCommandWire>);
    let mut pending = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let mut conflicted = use_signal(|| false);
    let mut applied_reload = use_signal(|| reload_generation);
    use_effect(use_reactive!(|reload_generation| {
        if *applied_reload.peek() != reload_generation && *conflicted.peek() {
            // Comparing a new context is explicit; preserve the user's answers.
            draft_version.set(None);
            retry.set(None);
            conflicted.set(false);
            message.set(None);
            field_errors.write().clear();
        }
        applied_reload.set(reload_generation);
    }));
    let feedback_id = format!("understanding-{}", mode.replace(' ', "-"));
    rsx! { details { class: "mt-4 rounded border border-rule p-4", summary { "{mode}" }
        form { "aria-label": "{mode}", "aria-describedby": "{feedback_id}",
            oninput: move |_| { if draft_version().is_none() { draft_version.set(Some(viewed_version)); } },
            onchange: move |_| { if draft_version().is_none() { draft_version.set(Some(viewed_version)); } },
            onsubmit: move |event| {
                event.prevent_default(); if pending() { return; }
                let version = *draft_version.write().get_or_insert(viewed_version);
                let f = fields(); let get = |name: &str| f.get(name).cloned().unwrap_or_default();
                field_errors.set(understanding_field_errors(mode, &f));
                let action = match mode {
                    "Add key question" => { let question = get("Key question"); if question.trim().is_empty() { message.set(Some("Enter a key question. Your inputs are retained.".into())); return; } UnderstandingActionWire::PoseKeyQuestion { question } },
                    "Check understanding" => {
                        if questions.is_empty() && personal.is_none() { message.set(Some("Add a key question before checking understanding. Your inputs are retained.".into())); return; }
                        let reason = get("Reason"); if reason.trim().is_empty() { message.set(Some("Enter a reason. Your inputs are retained.".into())); return; }
                        UnderstandingActionWire::RecordAlignment { topic_version: version, answers: alignment_answers(&questions, &answers.read(), &unclear.read()), reason, personal: personal.as_ref().map(|set| personal_request(set, &personal_text.read(), &personal_marks.read())) }
                    },
                    "Record stance" => {
                        let position = get("Position"); let audience = get("Visibility"); let reason = get("Reason");
                        if position.is_empty() || audience.is_empty() || reason.trim().is_empty() { message.set(Some("Choose Position and Visibility explicitly and enter a Reason. Your inputs are retained.".into())); return; }
                        UnderstandingActionWire::RecordStance { topic_version: version, position, reason, audience }
                    }, _ => return,
                };
                let request = retry().filter(|request| request.action == action).unwrap_or_else(|| UnderstandingCommandWire { command_id: Uuid::now_v7(), topic_id, action });
                retry.set(Some(request.clone())); pending.set(true); message.set(None);
                spawn(async move {
                    match submit_understanding(request).await {
                        Ok(_) => {
                            retry.set(None);
                            draft_version.set(None);
                            conflicted.set(false);
                            field_errors.write().clear();
                            fields.write().clear();
                            if mode == "Record stance" {
                                crate::sharing_policy::reset_registration_default(&mut fields.write(), crate::sharing_policy::RegistrationKind::Stance, &mut registration_generation.write());
                            }
                            answers.write().clear();
                            unclear.write().clear();
                            personal_text.write().clear();
                            personal_marks.write().clear();
                            message.set(Some("Committed.".into()));
                            oncommitted.call(());
                        },
                        Err(error) => { let (text, conflict) = submission_failure(error); if conflict { conflicted.set(true); } message.set(Some(text)); }
                    }
                    pending.set(false);
                });
            },
            fieldset { disabled: pending(),
                if mode == "Add key question" { p { "Visible to all topic members. Every key question must be answered for alignment." } TextField { name: "Key question", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true } }
                if mode == "Check understanding" {
                    for question in &questions {
                        { let id = question.question_id; let answer = answers.read().get(&id).cloned().unwrap_or_default(); let checked = unclear.read().get(&id).copied().unwrap_or(false);
                            rsx! { div { key: "{id}", class: "mt-3",
                                label { class: "flex flex-col", "{question.question}" textarea { value: "{answer}", oninput: move |event| { answers.write().insert(id, event.value()); } } }
                                label { input { r#type: "checkbox", "aria-label": "Meaning still unclear: {question.question}", checked, onchange: move |event| { unclear.write().insert(id, event.checked()); } } "Meaning still unclear" }
                            } }
                        }
                    }
                    if let Some(set) = &personal {
                        fieldset { class: "mt-3",
                            legend { "Your private key questions (only you can see these)" }
                            for question in &set.questions {
                                { let id = question.question_id; let answer = personal_text.read().get(&id).cloned().unwrap_or_default();
                                    rsx! { div { key: "{id}", class: "mt-3",
                                        label { class: "flex flex-col", "{question.question}" textarea { value: "{answer}", oninput: move |event| { personal_text.write().insert(id, event.value()); } } }
                                        for (index, text) in question.misunderstandings.iter().enumerate() {
                                            fieldset { key: "{index}", class: "mt-2",
                                                legend { "{text}" }
                                                label { input { r#type: "radio", name: "mark-{id}-{index}", "aria-label": "I understand: {text}", checked: personal_marks.read().get(&(id, index)) == Some(&MisunderstandingMarkWire::Understood), onchange: move |_| { personal_marks.write().insert((id, index), MisunderstandingMarkWire::Understood); } } " I understand" }
                                                label { input { r#type: "radio", name: "mark-{id}-{index}", "aria-label": "I disagree or have an objection: {text}", checked: personal_marks.read().get(&(id, index)) == Some(&MisunderstandingMarkWire::Disagree), onchange: move |_| { personal_marks.write().insert((id, index), MisunderstandingMarkWire::Disagree); } } " I disagree or have an objection" }
                                            }
                                        }
                                    } }
                                }
                            }
                            p { "Disagreeing is recorded only in your private check. To tell other members, raise an objection or record your stance." }
                        }
                    }
                    TextField { name: "Reason", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                }
                if mode == "Record stance" {
                    Choice { name: "Position", fields, errors: field_errors, scope: feedback_id.clone(), options: vec![("Support".into(), "Support".into()), ("Oppose".into(), "Oppose".into()), ("Undecided".into(), "Undecided".into())] }
                    TextField { name: "Reason", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                    Choice { name: "Visibility", fields, errors: field_errors, scope: feedback_id.clone(), options: vec![("Holder".into(), "Only me".into()), ("TopicMembers".into(), "Topic members".into())] }
                    {rsx! { crate::sharing_policy::RegistrationDefault { key: "stance-default-{registration_generation}", topic_id, kind: crate::sharing_policy::RegistrationKind::Stance, fields } }}
                }
                button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3", if pending() { "Committing…" } else { "{mode}" } }
            }
            if let Some(text) = message() { p { id: "{feedback_id}", role: "status", "{text}" } }
        }
    } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_errors_cover_each_required_field_and_recompute_after_correction() {
        let empty = Fields::new();
        assert_eq!(
            understanding_field_errors("Record stance", &empty),
            Fields::from([
                ("Position".into(), "Choose a position explicitly.".into()),
                ("Visibility".into(), "Choose visibility explicitly.".into()),
                ("Reason".into(), "Enter a reason.".into()),
            ])
        );
        let mut fields = Fields::from([("Position".into(), "Support".into())]);
        let errors = understanding_field_errors("Record stance", &fields);
        assert!(!errors.contains_key("Position"));
        assert_eq!(errors.len(), 2);
        fields.insert("Visibility".into(), "Holder".into());
        fields.insert("Reason".into(), " A reason ".into());
        assert!(understanding_field_errors("Record stance", &fields).is_empty());
        for (mode, field, message) in [
            ("Add key question", "Key question", "Enter a key question."),
            ("Check understanding", "Reason", "Enter a reason."),
        ] {
            assert_eq!(
                understanding_field_errors(mode, &empty),
                Fields::from([(field.into(), message.into())])
            );
            assert!(understanding_field_errors(
                mode,
                &Fields::from([(field.into(), "Answer".into())])
            )
            .is_empty());
        }
    }

    fn question(id: u128) -> KeyQuestionWire {
        KeyQuestionWire {
            question_id: Uuid::from_u128(id),
            question: format!("Question {id}"),
            posed_by: "member".into(),
            posed_at_micros: 0,
        }
    }

    #[test]
    fn alignment_answers_omit_blanks_but_keep_unclear_questions() {
        let questions = [question(1), question(2), question(3), question(4)];
        let answers = BTreeMap::from([
            (questions[0].question_id, " Answer ".into()),
            (questions[1].question_id, " \n ".into()),
        ]);
        let unclear = BTreeMap::from([(questions[2].question_id, true)]);
        assert_eq!(
            alignment_answers(&questions, &answers, &unclear),
            vec![
                KeyQuestionAnswerInputWire {
                    question_id: questions[0].question_id,
                    answer: " Answer ".into(),
                    meaning_unclear: false,
                },
                KeyQuestionAnswerInputWire {
                    question_id: questions[2].question_id,
                    answer: String::new(),
                    meaning_unclear: true,
                },
            ]
        );
    }
}

fn invalidation_text(change: &ideapot_wire::understanding::AlignmentInvalidationWire) -> String {
    let action = match change.cause.as_ref().map(|c| c.kind.as_str()) {
        Some("MaterialWithdrawn") => "was withdrawn".to_owned(),
        Some("MaterialAccessLost") => "has an unavailable original location".to_owned(),
        _ => format!(
            "changed from v{} to v{}",
            change.previous_version, change.version
        ),
    };
    format!(
        "No longer current: “{}” {} at Topic v{}. Reason: {}.",
        change.material_title, action, change.topic_version, change.reason
    )
}

#[cfg(test)]
mod withdrawal_tests {
    use super::*;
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
            let rendered = invalidation_text(&change);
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
        let mut vdom = VirtualDom::new_with_props(CheckRecord, CheckRecordProps { check });
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        assert!(html.contains("Topic context changed"));
        assert!(!html.contains("material"));
        assert!(!html.contains("changed from v"));
    }

    fn render_check(check: AlignmentCheckWire) -> String {
        let mut vdom = VirtualDom::new_with_props(CheckRecord, CheckRecordProps { check });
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

#[cfg(test)]
mod private_key_question_tests {
    use super::*;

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
        render(CheckRecord, CheckRecordProps { check })
    }

    const ONE_HELD: &str = "Alignment held at Topic v3: 1 key question(s) unanswered or unclear.";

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
            html.contains("Alignment held at Topic v3: 3 key question(s) unanswered or unclear."),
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
        rsx! {
            UnderstandingForm {
                mode: "Check understanding",
                topic_id: Uuid::from_u128(9),
                viewed_version: 5,
                questions: props.questions,
                personal: props.personal,
                reload_generation: 0,
                oncommitted: move |_| {},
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
                "Shared question<textarea",
                "<legend>Your private key questions (only you can see these)</legend>",
                format!("{Q1}<textarea").as_str(),
                format!("<legend>{P1}</legend>").as_str(),
                format!("aria-label=\"I understand: {P1}\"").as_str(),
                format!("aria-label=\"I disagree or have an objection: {P1}\"").as_str(),
                format!("{Q2}<textarea").as_str(),
                format!("<legend>{P2A}</legend>").as_str(),
                format!("aria-label=\"I understand: {P2A}\"").as_str(),
                format!("aria-label=\"I disagree or have an objection: {P2A}\"").as_str(),
                format!("<legend>{P2B}</legend>").as_str(),
                format!("aria-label=\"I understand: {P2B}\"").as_str(),
                format!("aria-label=\"I disagree or have an objection: {P2B}\"").as_str(),
                "Disagreeing is recorded only in your private check. To tell other members, raise an objection or record your stance.",
                "Reason",
            ],
        );
        assert_eq!(html.matches("type=\"radio\"").count(), 6);
        // No point starts marked: an unmarked point is unresolved.
        assert!(!html.contains("checked"), "{html}");
        assert!(!html.contains("role="), "{html}");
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
        assert!(form.contains("Shared question<textarea"), "{form}");
        assert!(form.contains("Meaning still unclear"));
        let record = render_check(check(Vec::new()));
        for html in [form, record] {
            for phrase in PRIVATE_PHRASES {
                assert!(!html.contains(phrase), "{phrase}\n{html}");
            }
        }
    }

    #[test]
    fn personal_request_answers_every_question_with_one_mark_per_point() {
        let set = set(PersonalSetStatusWire::Current, false);
        let (first, second) = (set.questions[0].question_id, set.questions[1].question_id);
        let text = BTreeMap::from([(second, " Second answer ".to_owned())]);
        let marks = BTreeMap::from([
            ((second, 1), MisunderstandingMarkWire::Disagree),
            // A mark for a point or question the set does not have is ignored.
            ((second, 5), MisunderstandingMarkWire::Understood),
            (
                (Uuid::from_u128(99), 0),
                MisunderstandingMarkWire::Understood,
            ),
        ]);
        assert_eq!(
            personal_request(&set, &text, &marks),
            PersonalAnswersInputWire {
                set_id: set.set_id,
                answers: vec![
                    PersonalAnswerInputWire {
                        question_id: first,
                        answer: String::new(),
                        marks: vec![MisunderstandingMarkWire::Unmarked],
                    },
                    PersonalAnswerInputWire {
                        question_id: second,
                        answer: " Second answer ".into(),
                        marks: vec![
                            MisunderstandingMarkWire::Unmarked,
                            MisunderstandingMarkWire::Disagree,
                        ],
                    },
                ],
            }
        );
        // With nothing entered every question is present and every point unmarked.
        let untouched = personal_request(&set, &BTreeMap::new(), &BTreeMap::new());
        assert_eq!(untouched.answers.len(), set.questions.len());
        for (answer, question) in untouched.answers.iter().zip(&set.questions) {
            assert_eq!(answer.answer, "");
            assert_eq!(answer.marks.len(), question.misunderstandings.len());
            assert!(answer
                .marks
                .iter()
                .all(|mark| *mark == MisunderstandingMarkWire::Unmarked));
        }
    }

    #[test]
    fn alignment_answers_never_carry_private_answers() {
        let set = set(PersonalSetStatusWire::Current, false);
        let shared = topic_question();
        // The private text map is separate; even an id collision in the shared
        // map cannot add a private question to the shared answers.
        let answers = BTreeMap::from([
            (shared.question_id, "Shared answer".to_owned()),
            (set.questions[0].question_id, "Private answer".to_owned()),
        ]);
        assert_eq!(
            alignment_answers(std::slice::from_ref(&shared), &answers, &BTreeMap::new()),
            vec![KeyQuestionAnswerInputWire {
                question_id: shared.question_id,
                answer: "Shared answer".into(),
                meaning_unclear: false,
            }]
        );
    }
}
