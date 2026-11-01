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
                    UnderstandingForm { mode: "Add key question", topic_id: data.topic_id, viewed_version: data.topic_version, questions: data.key_questions.clone(), reload_generation: reload(), oncommitted: move |_| resource.restart() }
                    h3 { class: "mt-5 font-semibold", "Your understanding" }
                    p { "Only you can see your understanding checks." }
                    p { "An understanding check is not agreement with any decision." }
                    UnderstandingForm { mode: "Check understanding", topic_id: data.topic_id, viewed_version: data.topic_version, questions: data.key_questions.clone(), reload_generation: reload(), oncommitted: move |_| resource.restart() }
                    if let Some(check) = data.my_checks.first() {
                        CheckRecord { check: check.clone() }
                        if check.invalidation.is_some() {
                            p { "Check your understanding again at Topic v{data.topic_version}; only this topic's key questions need re-checking." }
                        }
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
    reload_generation: u64,
    oncommitted: EventHandler<()>,
) -> Element {
    let mut fields = use_signal(BTreeMap::<String, String>::new);
    let mut registration_generation = use_signal(|| 0_u64);
    let mut field_errors = use_signal(Fields::new);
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
