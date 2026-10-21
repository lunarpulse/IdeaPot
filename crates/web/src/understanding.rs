// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-07 keeps private understanding and independently disclosed stance separate.
use crate::workbench::{submission_failure, utc, Choice, TextField};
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
        state
            .workbench_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_access
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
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
        section { "data-component": "alignment-record", "data-hydrated": "{hydrated}", class: "mt-8 rounded border border-rule bg-surface-card p-5",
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
                    UnderstandingForm { mode: "Add key question", topic_id: data.topic_id, viewed_version: data.topic_version, questions: data.key_questions.clone(), reload_generation: reload(), oncommitted: move |_| resource.restart() }
                    h3 { class: "mt-5 font-semibold", "Your understanding" }
                    p { "Only you can see your understanding checks." }
                    p { "An understanding check is not agreement with any decision." }
                    UnderstandingForm { mode: "Check understanding", topic_id: data.topic_id, viewed_version: data.topic_version, questions: data.key_questions.clone(), reload_generation: reload(), oncommitted: move |_| resource.restart() }
                    if let Some(check) = data.my_checks.first() {
                        CheckRecord { check: check.clone() }
                        if check.topic_version != data.topic_version { p { "Recorded for Topic v{check.topic_version}; the topic is now at v{data.topic_version}." } }
                    } else { p { "None yet" } }
                    if data.my_checks.len() > 1 { details { summary { "Understanding history" } for check in data.my_checks.iter().skip(1) { CheckRecord { key: "{check.alignment_id}", check: check.clone() } } } }
                    h3 { class: "mt-5 font-semibold", "Your stance" }
                    p { "Recorded separately from your understanding check; not agreement with a decision." }
                    UnderstandingForm { mode: "Record stance", topic_id: data.topic_id, viewed_version: data.topic_version, questions: data.key_questions.clone(), reload_generation: reload(), oncommitted: move |_| resource.restart() }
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
        .count();
    rsx! { article { class: "mt-4 rounded border border-rule p-4",
        if check.outcome == "Aligned" { p { "Aligned at Topic v{check.topic_version}." } }
        else { p { "Alignment held at Topic v{check.topic_version}: {unresolved} key question(s) unanswered or unclear." } }
        p { "{check.reason}" } p { "{utc(check.recorded_at_micros)}" }
        for answer in &check.answers { div { p { "{answer.question}" } p { "{answer.answer.as_deref().unwrap_or(\"Unanswered\")}" } if answer.meaning_unclear { p { "Meaning still unclear" } } } }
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

#[component]
fn UnderstandingForm(
    mode: &'static str,
    topic_id: Uuid,
    viewed_version: u64,
    questions: Vec<KeyQuestionWire>,
    reload_generation: u64,
    oncommitted: EventHandler<()>,
) -> Element {
    let mut fields = use_signal(BTreeMap::<String, String>::new);
    let mut answers = use_signal(BTreeMap::<Uuid, String>::new);
    let mut unclear = use_signal(BTreeMap::<Uuid, bool>::new);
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
                let action = match mode {
                    "Add key question" => { let question = get("Key question"); if question.trim().is_empty() { message.set(Some("Enter a key question. Your inputs are retained.".into())); return; } UnderstandingActionWire::PoseKeyQuestion { question } },
                    "Check understanding" => {
                        if questions.is_empty() { message.set(Some("Add a key question before checking understanding. Your inputs are retained.".into())); return; }
                        let reason = get("Reason"); if reason.trim().is_empty() { message.set(Some("Enter a reason. Your inputs are retained.".into())); return; }
                        UnderstandingActionWire::RecordAlignment { topic_version: version, answers: alignment_answers(&questions, &answers.read(), &unclear.read()), reason }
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
                        Ok(_) => { retry.set(None); draft_version.set(None); conflicted.set(false); fields.write().clear(); answers.write().clear(); unclear.write().clear(); message.set(Some("Committed.".into())); oncommitted.call(()); },
                        Err(error) => { let (text, conflict) = submission_failure(error); conflicted.set(conflict); message.set(Some(text)); }
                    }
                    pending.set(false);
                });
            },
            fieldset { disabled: pending(),
                if mode == "Add key question" { p { "Visible to all topic members. Every key question must be answered for alignment." } TextField { name: "Key question", fields, multiline: true } }
                if mode == "Check understanding" {
                    for question in &questions {
                        { let id = question.question_id; let answer = answers.read().get(&id).cloned().unwrap_or_default(); let checked = unclear.read().get(&id).copied().unwrap_or(false);
                            rsx! { div { key: "{id}", class: "mt-3",
                                label { class: "flex flex-col", "{question.question}" textarea { value: "{answer}", oninput: move |event| { answers.write().insert(id, event.value()); } } }
                                label { input { r#type: "checkbox", checked, onchange: move |event| { unclear.write().insert(id, event.checked()); } } "Meaning still unclear" }
                            } }
                        }
                    }
                    TextField { name: "Reason", fields, multiline: true }
                }
                if mode == "Record stance" {
                    Choice { name: "Position", fields, options: vec![("Support".into(), "Support".into()), ("Oppose".into(), "Oppose".into()), ("Undecided".into(), "Undecided".into())] }
                    TextField { name: "Reason", fields, multiline: true }
                    Choice { name: "Visibility", fields, options: vec![("Holder".into(), "Only me".into()), ("TopicMembers".into(), "Topic members".into())] }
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

    fn question(id: u128) -> KeyQuestionWire {
        KeyQuestionWire {
            question_id: Uuid::from_u128(id),
            question: format!("Question {id}"),
            posed_by: "member".into(),
            posed_at_micros: 0,
        }
    }

    #[test]
    fn alignment_retry_ignores_untouched_questions_added_by_live_refresh() {
        let first = question(1);
        let second = question(2);
        let answers = BTreeMap::from([(first.question_id, " My answer ".into())]);
        let unclear = BTreeMap::new();
        let action = UnderstandingActionWire::RecordAlignment {
            topic_version: 5,
            answers: alignment_answers(std::slice::from_ref(&first), &answers, &unclear),
            reason: "My reason".into(),
        };
        let saved = UnderstandingCommandWire {
            command_id: Uuid::from_u128(10),
            topic_id: Uuid::from_u128(20),
            action,
        };
        let refreshed_action = UnderstandingActionWire::RecordAlignment {
            topic_version: 5,
            answers: alignment_answers(&[first, second], &answers, &unclear),
            reason: "My reason".into(),
        };
        assert_eq!(saved.action, refreshed_action);
        assert_eq!(
            Some(saved.clone()).filter(|request| request.action == refreshed_action),
            Some(saved),
            "an unedited retry retains the original command ID and pinned version"
        );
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
