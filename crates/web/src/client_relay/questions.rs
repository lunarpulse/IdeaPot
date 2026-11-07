// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;

/// The question form, and after an unknown outcome, in its place, the
/// action that sends the exact retained request again.
#[component]
pub(super) fn PoseCommand(
    topic_id: Uuid,
    controller: Controller<PoseClientQuestionWire>,
    onpose: EventHandler<PoseClientQuestionWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let (pending, unknown) = {
        let retry = retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        if !unknown {
            details { class: "mt-4 rounded border border-rule p-4",
                summary { "{POSE_FORM}" }
                p { id: "client-question-help", "{POSE_HELP}" }
                form { "aria-label": "{POSE_FORM}", "aria-describedby": "client-question-help",
                    onsubmit: move |event| {
                        event.prevent_default();
                        let question = match validate_question(&fields.read()) {
                            Ok(question) => question,
                            Err(found) => { errors.set(found); return; }
                        };
                        errors.write().clear();
                        // A question has no version: the request is fixed by its input.
                        let request = retry.write().submit(0, |_| PoseClientQuestionWire {
                            command_id: Uuid::nil(),
                            topic_id,
                            question,
                        });
                        if let Some(request) = request { onpose.call(request); }
                    },
                    fieldset { disabled: pending,
                        TextField { name: QUESTION, fields, errors, scope: POSE_SCOPE.to_owned(), multiline: true }
                        button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                            if pending { "Saving…" } else { "Save question" }
                        }
                    }
                }
            }
        }
        if unknown {
            Recovery { unknown: UNKNOWN_TEXT, id: POSE_SCOPE.to_owned(), wording: POSE_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
        }
        OutcomeLine { id: POSE_SCOPE.to_owned(), slot: controller.outcome }
    }
}

/// One listed question. It owns the question's answer, relay and
/// no-response commands, so a request in flight still reports its result
/// and an unknown outcome keeps its recovery through live updates, reloads
/// and the no-response form going away when the question's stage changes.
#[component]
pub(super) fn QuestionItem(
    topic_id: Uuid,
    question: ClientQuestionWire,
    targets: ClientContextCandidatesWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let answer = use_controller::<RecordClientAnswerWire>(reload_generation);
    let relay = use_controller::<RecordClientQuestionRelayedWire>(reload_generation);
    let no_response = use_controller::<RecordClientNoResponseWire>(reload_generation);
    let send = move |request: RecordClientAnswerWire| {
        answer.sending();
        spawn(async move {
            if let Some(result) = answer.settle::<<RecordClientAnswerWire as RelayCommand>::Result>(
                record_client_answer(request).await,
                RecordClientAnswerWire::CONFLICT,
            ) {
                answer.report(true, answered_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    let send_relay = move |request: RecordClientQuestionRelayedWire| {
        relay.sending();
        spawn(async move {
            if let Some(result) = relay
                .settle::<<RecordClientQuestionRelayedWire as RelayCommand>::Result>(
                    record_client_question_relayed(request).await,
                    RecordClientQuestionRelayedWire::CONFLICT,
                )
            {
                relay.report(true, relayed_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    let send_no_response = move |request: RecordClientNoResponseWire| {
        no_response.sending();
        // The result names the relay the request was for.
        let after = request.relay;
        spawn(async move {
            if let Some(result) = no_response
                .settle::<<RecordClientNoResponseWire as RelayCommand>::Result>(
                    record_client_no_response(request).await,
                    RecordClientNoResponseWire::CONFLICT,
                )
            {
                no_response.report(true, no_response_text(&result, after));
                oncommitted.call(result.cursor);
            }
        });
    };
    rsx! {
        QuestionRecord { topic_id, question, targets, reload_generation, answer, onanswer: send, onrecover: move |_| { if let Some(request) = answer.recover() { send(request); } },
            relay, onrelay: send_relay, onrecoverrelay: move |_| { if let Some(request) = relay.recover() { send_relay(request); } },
            no_response, onnoresponse: send_no_response, onrecovernoresponse: move |_| { if let Some(request) = no_response.recover() { send_no_response(request); } },
            oncommitted
        }
    }
}

/// Whether a command's request is in flight, and whether its outcome is
/// unknown.
pub(super) fn progress<T: 'static>(controller: Controller<T>) -> (bool, bool) {
    let retry = controller.retry.read();
    (retry.pending, retry.unknown)
}

/// The question's lines: the team's question, its relay and no-response
/// records, whether it is unconfirmed by client and at which stage, the
/// client's answers, then its commands. While any of its three commands has
/// an unknown outcome, the question offers no form at all, only that
/// command's recovery; the answer's lines always come last.
#[component]
pub(super) fn QuestionRecord(
    topic_id: Uuid,
    question: ClientQuestionWire,
    targets: ClientContextCandidatesWire,
    reload_generation: u64,
    answer: Controller<RecordClientAnswerWire>,
    onanswer: EventHandler<RecordClientAnswerWire>,
    onrecover: EventHandler<()>,
    relay: Controller<RecordClientQuestionRelayedWire>,
    onrelay: EventHandler<RecordClientQuestionRelayedWire>,
    onrecoverrelay: EventHandler<()>,
    no_response: Controller<RecordClientNoResponseWire>,
    onnoresponse: EventHandler<RecordClientNoResponseWire>,
    onrecovernoresponse: EventHandler<()>,
    oncommitted: EventHandler<String>,
) -> Element {
    let n = question.question;
    let id = format!("client-question-{n}");
    let scope = answer_scope(n);
    let relay_id = relay_scope(n);
    let no_response_id = no_response_scope(n);
    let (pending, answer_unknown) = progress(answer);
    let (relay_pending, relay_unknown) = progress(relay);
    let (no_response_pending, no_response_unknown) = progress(no_response);
    let unknown = answer_unknown || relay_unknown || no_response_unknown;
    // A no response is for the latest relay of a question at the relayed
    // stage, as read; no form is offered while any outcome is unknown.
    let no_response_relay = match question.status {
        ClientQuestionStatusWire::Relayed if !unknown => {
            question.relays.last().map(|relayed| relayed.relay)
        }
        _ => None,
    };
    rsx! {
        li { id: "{id}", "data-question-status": status_attr(&question.status), class: "rounded border border-rule p-4",
            p { id: "{id}-kind", "data-record-kind": "team_question", "{TEAM_QUESTION}" }
            h3 { class: "font-semibold", "Question {n}" }
            p { id: "{id}-text", class: "whitespace-pre-wrap", "{question.text}" }
            p { id: "{id}-by", "Written by {question.author} at Topic v{question.topic_version} · {utc(question.posed_at_micros)}" }
            if !question.relays.is_empty() {
                ul { id: "{id}-relays", class: "mt-3 flex flex-col gap-2",
                    for relayed in question.relays.iter() {
                        QuestionRelayItem { key: "{relayed.relay}", relayed: relayed.clone() }
                    }
                }
            }
            if !question.no_responses.is_empty() {
                ul { id: "{id}-no-responses", class: "mt-3 flex flex-col gap-2",
                    for recorded in question.no_responses.iter() {
                        NoResponseItem { key: "{recorded.no_response}", recorded: recorded.clone() }
                    }
                }
            }
            if question.answers.is_empty() {
                p { id: "{id}-status", "data-record-kind": "no_answer_recorded", "{NO_ANSWER}" }
                if let Some(stage) = stage_text(&question.status) {
                    p { id: "{id}-unconfirmed", "data-record-kind": "client_unconfirmed", "{UNCONFIRMED}" }
                    p { id: "{id}-stage", "{stage}" }
                }
            }
            if !question.answers.is_empty() {
                ul { id: "{id}-answers", class: "mt-3 flex flex-col gap-3",
                    for statement in question.answers.iter() {
                        StatementItem { key: "{statement.statement}", topic_id, said: Statement::answer(statement), targets: targets.clone(), reload_generation, oncommitted, hide_forms: unknown }
                    }
                }
            }
            if !unknown {
                RelayForm { topic_id, question: n, controller: relay, onrelay }
            }
            if let Some(latest) = no_response_relay {
                NoResponseForm { topic_id, question: n, relay: latest, controller: no_response, onnoresponse }
            }
            if relay_unknown {
                Recovery { unknown: UNKNOWN_TEXT, id: relay_id.clone(), wording: RELAY_RECOVERY, pending: relay_pending, onretry: move |_| onrecoverrelay.call(()) }
            }
            OutcomeLine { id: relay_id, slot: relay.outcome }
            if no_response_unknown {
                Recovery { unknown: UNKNOWN_TEXT, id: no_response_id.clone(), wording: NO_RESPONSE_RECOVERY, pending: no_response_pending, onretry: move |_| onrecovernoresponse.call(()) }
            }
            OutcomeLine { id: no_response_id, slot: no_response.outcome }
            if !unknown {
                AnswerForm { topic_id, question: n, targets, controller: answer, onanswer }
            }
            if answer_unknown {
                Recovery { unknown: UNKNOWN_TEXT, id: scope.clone(), wording: ANSWER_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
            }
            OutcomeLine { id: scope.clone(), slot: answer.outcome }
        }
    }
}

/// One relay of a question to the client, as a member recorded it.
#[component]
fn QuestionRelayItem(relayed: ClientQuestionRelayWire) -> Element {
    let r = relayed.relay;
    let item = format!("client-question-relay-{r}");
    rsx! {
        li { id: "{item}", "data-record-kind": "question_relayed", class: "rounded border border-rule p-3",
            p { id: "{item}-kind", "{RELAYED_KIND}" }
            p { id: "{item}-source", "Relay {r}: relayed by {relayed.relayer} · {channel_text(&relayed.channel)} · relayed on {utc_date(relayed.relayed_on_micros)}" }
            p { id: "{item}-recorded", "Recorded at Topic v{relayed.topic_version} · {utc(relayed.recorded_at_micros)}" }
        }
    }
}

/// One recorded no response, with why and for which relay; it stays listed
/// after a later relay or a later client answer.
#[component]
fn NoResponseItem(recorded: ClientNoResponseWire) -> Element {
    let item = format!("client-question-no-response-{}", recorded.no_response);
    rsx! {
        li { id: "{item}", "data-record-kind": "no_response_recorded", class: "rounded border border-rule p-3",
            p { id: "{item}-kind", "{NO_RESPONSE_KIND}" }
            p { id: "{item}-reason", class: "whitespace-pre-wrap", "{recorded.reason}" }
            p { id: "{item}-source", "Checked on {utc_date(recorded.checked_on_micros)} for relay {recorded.relay} · recorded by {recorded.recorder} at Topic v{recorded.topic_version} · {utc(recorded.recorded_at_micros)}" }
        }
    }
}

/// The relay form of every question.
#[component]
fn RelayForm(
    topic_id: Uuid,
    question: u64,
    controller: Controller<RecordClientQuestionRelayedWire>,
    onrelay: EventHandler<RecordClientQuestionRelayedWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let scope = relay_scope(question);
    let help = format!("{scope}-help");
    let form_name = relay_form(question);
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{form_name}" }
            p { id: "{help}", "{RELAY_HELP}" }
            form { "aria-label": "{form_name}", "aria-describedby": "{help}",
                onsubmit: move |event| {
                    event.prevent_default();
                    let input = match validate_relay(&fields.read()) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    // A relay has no version of its own: the request is fixed
                    // by its input.
                    let request = retry.write().submit(0, |_| RecordClientQuestionRelayedWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        question,
                        channel: input.channel,
                        relayed_on_micros: input.relayed_on_micros,
                    });
                    if let Some(request) = request { onrelay.call(request); }
                },
                fieldset { disabled: pending,
                    Choice { name: CHANNEL, options: channel_options(), fields, errors, scope: scope.clone() }
                    TextField { name: RELAYED_ON, fields, errors, scope: scope.clone() }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record relay" }
                    }
                }
            }
        }
    }
}

/// The first edit pins the relay a no response is drafted for, so a later
/// relay that a live update or a reload shows meanwhile cannot silently
/// retarget the draft; the server refuses the pinned relay once it is no
/// longer the latest, and only a reload after that conflict drafts anew.
pub(super) fn pin_no_response_relay(
    mut retry: Signal<Retry<RecordClientNoResponseWire>>,
    relay: u64,
) {
    if retry.peek().draft.is_none() {
        retry.write().drafting(relay);
    }
}

/// A no-response submission: the relay the draft is pinned to (the latest
/// relay on screen when nothing pinned it yet), and the retained request
/// for unchanged input; none while a request is in flight or unknown.
pub(super) fn submit_no_response(
    mut retry: Signal<Retry<RecordClientNoResponseWire>>,
    topic_id: Uuid,
    question: u64,
    latest_relay: u64,
    input: NoResponseInput,
) -> Option<RecordClientNoResponseWire> {
    retry
        .write()
        .submit(latest_relay, |relay| RecordClientNoResponseWire {
            command_id: Uuid::nil(),
            topic_id,
            question,
            relay,
            checked_on_micros: input.checked_on_micros,
            reason: input.reason,
        })
}

/// The no-response form of a question at the relayed stage. Its help names
/// the latest relay on screen; a submission sends the relay the draft is
/// pinned to, else that latest relay.
#[component]
fn NoResponseForm(
    topic_id: Uuid,
    question: u64,
    relay: u64,
    controller: Controller<RecordClientNoResponseWire>,
    onnoresponse: EventHandler<RecordClientNoResponseWire>,
) -> Element {
    let Controller {
        retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let scope = no_response_scope(question);
    let help = format!("{scope}-help");
    let form_name = no_response_form(question);
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{form_name}" }
            p { id: "{help}", "{no_response_help(relay)}" }
            form { "aria-label": "{form_name}", "aria-describedby": "{help}",
                oninput: move |_| pin_no_response_relay(retry, relay),
                onchange: move |_| pin_no_response_relay(retry, relay),
                onsubmit: move |event| {
                    event.prevent_default();
                    let input = match validate_no_response(&fields.read()) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    if let Some(request) = submit_no_response(retry, topic_id, question, relay, input) {
                        onnoresponse.call(request);
                    }
                },
                fieldset { disabled: pending,
                    TextField { name: NO_RESPONSE_REASON, fields, errors, scope: scope.clone(), multiline: true }
                    TextField { name: CHECKED_ON, fields, errors, scope: scope.clone() }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record no response" }
                    }
                }
            }
        }
    }
}

/// The records of one reflected read. It owns the question, opinion and
/// result relay commands and the result preview, so their retained requests
/// and what the preview captured outlive the forms and every live re-read;
/// `reload_generation` counts explicit reloads and `oncommitted` receives
/// the commit cursor of a confirmed command.
#[component]
pub(super) fn ClientRelayRecords(
    topic_id: Uuid,
    data: ClientRelayWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let pose = use_controller::<PoseClientQuestionWire>(reload_generation);
    let opinion = use_controller::<RecordClientOpinionWire>(reload_generation);
    let result = use_controller::<RecordResultReviewRelayWire>(reload_generation);
    let preview = use_signal(|| None::<PreviewState>);
    // Each form and its recovery share one path, spawned from this stable
    // scope; the recovery supplies the exact retained request.
    let send = move |request: PoseClientQuestionWire| {
        pose.sending();
        spawn(async move {
            if let Some(result) = pose.settle::<<PoseClientQuestionWire as RelayCommand>::Result>(
                pose_client_question(request).await,
                PoseClientQuestionWire::CONFLICT,
            ) {
                pose.report(true, posed_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    let send_opinion = move |request: RecordClientOpinionWire| {
        opinion.sending();
        spawn(async move {
            if let Some(result) = opinion
                .settle::<<RecordClientOpinionWire as RelayCommand>::Result>(
                    record_client_opinion(request).await,
                    RecordClientOpinionWire::CONFLICT,
                )
            {
                opinion.report(true, opinion_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    // A confirmed relay closes the preview; its result line takes focus.
    let send_result = move |request: RecordResultReviewRelayWire| {
        result.sending();
        spawn(async move {
            if let Some(receipt) = result
                .settle::<<RecordResultReviewRelayWire as RelayCommand>::Result>(
                    record_result_review_relay(request).await,
                    RecordResultReviewRelayWire::CONFLICT,
                )
            {
                close_preview(preview, false);
                result.report(true, result_relayed_text(&receipt));
                oncommitted.call(receipt.cursor);
            }
        });
    };
    rsx! {
        RecordsBody { topic_id, data, reload_generation, pose, onpose: send, onrecover: move |_| { if let Some(request) = pose.recover() { send(request); } },
            opinion, onopinion: send_opinion, onrecoveropinion: move |_| { if let Some(request) = opinion.recover() { send_opinion(request); } },
            result, preview, onresult: send_result, onrecoverresult: move |_| { if let Some(request) = result.recover() { send_result(request); } },
            oncommitted
        }
    }
}

#[component]
pub(super) fn RecordsBody(
    topic_id: Uuid,
    data: ClientRelayWire,
    reload_generation: u64,
    pose: Controller<PoseClientQuestionWire>,
    onpose: EventHandler<PoseClientQuestionWire>,
    onrecover: EventHandler<()>,
    opinion: Controller<RecordClientOpinionWire>,
    onopinion: EventHandler<RecordClientOpinionWire>,
    onrecoveropinion: EventHandler<()>,
    result: Controller<RecordResultReviewRelayWire>,
    preview: Signal<Option<PreviewState>>,
    onresult: EventHandler<RecordResultReviewRelayWire>,
    onrecoverresult: EventHandler<()>,
    oncommitted: EventHandler<String>,
) -> Element {
    rsx! {
        p { "Topic v{data.topic_version} · Read at {utc(data.read_at_micros)}" }
        p { id: "client-relay-boundary", "{BOUNDARY}" }
        p { id: "client-relay-context-boundary", "The no-change rule above applies to answers with no records marked as changed. Marking a record changes the existing context and can open reconsideration of official content." }
        section { id: "client-questions", "aria-labelledby": "client-questions-heading", class: "mt-5 rounded border border-rule p-5",
            h2 { id: "client-questions-heading", class: "text-doc-h3", "Client questions and answers" }
            p { id: "client-questions-unconfirmed-help", "{UNCONFIRMED_HELP}" }
            PoseCommand { topic_id, controller: pose, onpose, onrecover }
            if data.questions.is_empty() {
                p { id: "client-questions-none", "{NO_QUESTIONS}" }
            } else {
                ol { id: "client-questions-list", class: "mt-4 flex flex-col gap-4",
                    for question in data.questions.iter() {
                        QuestionItem { key: "{question.question}", topic_id, question: question.clone(), targets: data.context_targets.clone(), reload_generation, oncommitted }
                    }
                }
            }
        }
        section { id: "client-opinions", "aria-labelledby": "client-opinions-heading", class: "mt-5 rounded border border-rule p-5",
            h2 { id: "client-opinions-heading", class: "text-doc-h3", "Client opinions" }
            OpinionCommand { topic_id, targets: data.context_targets.clone(), controller: opinion, onopinion, onrecover: onrecoveropinion }
            if data.opinions.is_empty() {
                p { id: "client-opinions-none", "{NO_OPINIONS}" }
            } else {
                ol { id: "client-opinions-list", class: "mt-4 flex flex-col gap-4",
                    for said in data.opinions.iter() {
                        StatementItem { key: "{said.statement}", topic_id, said: Statement::opinion(said), targets: data.context_targets.clone(), reload_generation, oncommitted }
                    }
                }
            }
        }
        ResultReviewSection { topic_id, official: data.official.clone(), relays: data.result_relays.clone(),
            latest_review: data.latest_client_review,
            targets: data.context_targets.clone(), candidates: data.review_evidence_candidates.clone(),
            reload_generation, oncommitted,
            controller: result, preview, onrelay: onresult, onrecover: onrecoverresult
        }
    }
}
