// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;

/// What a result preview captured when it opened: the official version and
/// where it stood. The request carries exactly these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PreviewKey {
    pub(super) official_version: u64,
    pub(super) agreement: Option<OfficialAgreementStateWire>,
}

impl PreviewKey {
    pub(super) fn of(official: &ClientRelayOfficialWire) -> Self {
        Self {
            official_version: official.official_version,
            agreement: official.agreement,
        }
    }
}

/// An open result preview, or one a later read made invalid: it stays
/// invalid until the member closes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PreviewState {
    Open(PreviewKey),
    Invalidated,
}

/// Closes the result preview; `refocus` returns focus to its opener.
pub(super) fn close_preview(mut preview: Signal<Option<PreviewState>>, refocus: bool) {
    preview.set(None);
    if refocus {
        restore_focus(RESULT_OPENER_ID);
    }
}

/// The result review: the client review line of the current official
/// version, the preview and its relay form, and the recorded result relays,
/// newest first. While the relay's outcome is unknown, neither the opener
/// nor the preview is offered, only the recovery that sends the exact
/// retained request again, whatever official version a later read shows.
#[component]
pub(super) fn ResultReviewSection(
    topic_id: Uuid,
    official: Option<ClientRelayOfficialWire>,
    relays: Vec<ResultRelayWire>,
    latest_review: Option<LatestClientReviewWire>,
    controller: Controller<RecordResultReviewRelayWire>,
    mut preview: Signal<Option<PreviewState>>,
    onrelay: EventHandler<RecordResultReviewRelayWire>,
    onrecover: EventHandler<()>,
    targets: ClientContextCandidatesWire,
    candidates: Vec<ClientReviewEvidenceCandidateWire>,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let current = official.as_ref().map(PreviewKey::of);
    // A read that shows another official version or standing invalidates an
    // open preview for good.
    use_effect(use_reactive!(|current| {
        let opened = *preview.peek();
        if let Some(PreviewState::Open(opened)) = opened {
            if Some(opened) != current {
                preview.set(Some(PreviewState::Invalidated));
            }
        }
    }));
    // The same rule before the effect has run, so this render never offers
    // a form for values the read no longer shows.
    let shown = match preview() {
        Some(PreviewState::Open(opened)) if Some(opened) == current => {
            Some(PreviewState::Open(opened))
        }
        Some(_) => Some(PreviewState::Invalidated),
        None => None,
    };
    let (pending, unknown) = progress(controller);
    let latest = relays.first().map(latest_relay);
    let review = official.as_ref().map(|official| {
        client_review_status(
            official.official_version,
            latest.as_ref(),
            latest_review.as_ref(),
        )
    });
    rsx! {
        section { id: "client-result-review", "aria-labelledby": "client-result-review-heading", class: "mt-5 rounded border border-rule p-5",
            h2 { id: "client-result-review-heading", class: "text-doc-h3", "{RESULT_HEADING}" }
            p { id: "client-result-review-help", "{RESULT_HELP}" }
            if let (Some(official), Some((review, past, line))) = (official, review) {
                p { id: "client-result-review-status", "data-client-review": review, "data-past-client-review": past, "{line}" }
                if !unknown {
                    button { id: RESULT_OPENER_ID, r#type: "button", class: "mt-3 rounded border border-rule px-4 py-3",
                        "aria-disabled": "{shown == Some(PreviewState::Invalidated)}",
                        onclick: move |_| {
                            if shown != Some(PreviewState::Invalidated) {
                                preview.set(current.map(PreviewState::Open));
                            }
                        },
                        "{RESULT_OPENER}"
                    }
                    if let Some(state) = shown {
                        ResultPreview { topic_id, official: official.clone(), state, controller, preview, onrelay }
                    }
                }
            } else {
                p { id: "client-result-review-none", "{NO_OFFICIAL}" }
            }
            if unknown {
                Recovery { unknown: UNKNOWN_TEXT, id: RESULT_SCOPE.to_owned(), wording: RESULT_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
            }
            OutcomeLine { id: RESULT_SCOPE.to_owned(), slot: controller.outcome }
            if relays.is_empty() {
                p { id: "client-result-relays-none", "{NO_RESULT_RELAYS}" }
            } else {
                ol { id: "client-result-relays", class: "mt-4 flex flex-col gap-4",
                    for relayed in relays.iter() {
                        // While a result relay's outcome is unknown the
                        // section keeps only its recovery: no response form
                        // either.
                        ResultRelayItem { key: "{relayed.result_relay}", topic_id, relayed: relayed.clone(),
                            targets: targets.clone(), candidates: candidates.clone(), reload_generation, hide_forms: unknown, oncommitted
                        }
                    }
                }
            }
        }
    }
}

/// The preview region: exactly the official content relayed and where its
/// version stands, the fixed boundary sentence and the relay form; or, once
/// a read changed the official version or its standing, only why it is no
/// longer valid. The form sends what the preview captured when it opened.
#[component]
fn ResultPreview(
    topic_id: Uuid,
    official: ClientRelayOfficialWire,
    state: PreviewState,
    controller: Controller<RecordResultReviewRelayWire>,
    preview: Signal<Option<PreviewState>>,
    onrelay: EventHandler<RecordResultReviewRelayWire>,
) -> Element {
    let PreviewState::Open(key) = state else {
        return rsx! {
            section { id: "client-result-preview", "aria-label": RESULT_PREVIEW, tabindex: "-1",
                onmounted: move |event| { if crate::workbench::focus_was_lost() { spawn(async move { let _ = event.set_focus(true).await; }); } },
                onkeydown: move |event| { if event.key() == Key::Escape { close_preview(preview, true); } },
                p { id: "client-result-preview-invalid", "{RESULT_INVALID}" }
                button { r#type: "button", class: "mt-2 rounded border border-rule px-4 py-3", onclick: move |_| close_preview(preview, true), "Close" }
            }
        };
    };
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let n = key.official_version;
    let officialized_at = official.officialized_at_micros;
    rsx! {
        section { id: "client-result-preview", "aria-label": RESULT_PREVIEW, tabindex: "-1", class: "mt-4 rounded border border-rule p-4",
            onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
            onkeydown: move |event| { if event.key() == Key::Escape { close_preview(preview, true); } },
            h3 { class: "font-semibold", "Relay preview: official version {n}" }
            p { id: "client-result-preview-version", "Official version {n} · Decision wording v{official.wording_version} · Topic v{official.topic_version} · officialized {utc(officialized_at)}" }
            p { id: "client-result-preview-standing", "data-official-standing": standing_attr(key.agreement), "{preview_standing_text(n, key.agreement)}" }
            h4 { "Wording" }
            p { id: "client-result-preview-wording", class: "whitespace-pre-wrap", "{official.wording}" }
            h4 { "Conditions" }
            p { id: "client-result-preview-conditions", class: "whitespace-pre-wrap", "{official.conditions.as_deref().unwrap_or(NONE_STATED)}" }
            h4 { "Uncertainty" }
            p { id: "client-result-preview-uncertainty", class: "whitespace-pre-wrap", "{official.uncertainty.as_deref().unwrap_or(NONE_STATED)}" }
            p { id: "client-result-preview-boundary", "{RESULT_BOUNDARY}" }
            p { id: "client-result-preview-excluded", "{RESULT_EXCLUDED}" }
            form { "aria-label": RESULT_FORM, "aria-describedby": "client-result-preview-boundary",
                onsubmit: move |event| {
                    event.prevent_default();
                    let input = match validate_result_relay(&fields.read(), officialized_at) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    // The request carries the official version and standing
                    // the preview captured, never later ones.
                    let request = retry.write().submit(key.official_version, |_| RecordResultReviewRelayWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        official_version: key.official_version,
                        agreement: key.agreement,
                        channel: input.channel,
                        relayed_on_micros: input.relayed_on_micros,
                    });
                    if let Some(request) = request { onrelay.call(request); }
                },
                fieldset { disabled: pending,
                    Choice { name: CHANNEL, options: channel_options(), fields, errors, scope: RESULT_SCOPE.to_owned() }
                    TextField { name: RELAYED_ON, fields, errors, scope: RESULT_SCOPE.to_owned() }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record result relay" }
                    }
                }
            }
            button { r#type: "button", class: "mt-2 rounded border border-rule px-4 py-3", onclick: move |_| close_preview(preview, true), "Close preview" }
        }
    }
}

/// One recorded result relay. It owns the relay's response command, keyed
/// by the relay number (relays are never removed), so a request in flight
/// still reports its result and an unknown outcome keeps its exact request
/// and its recovery through live updates, reloads and the response form
/// going away.
#[component]
pub(super) fn ResultRelayItem(
    topic_id: Uuid,
    relayed: ResultRelayWire,
    targets: ClientContextCandidatesWire,
    candidates: Vec<ClientReviewEvidenceCandidateWire>,
    reload_generation: u64,
    hide_forms: bool,
    oncommitted: EventHandler<String>,
) -> Element {
    let review = use_controller::<RecordClientReviewWire>(reload_generation);
    let send = move |request: RecordClientReviewWire| {
        review.sending();
        // The result names the relay the request was for.
        let k = request.result_relay;
        spawn(async move {
            if let Some(result) = review.settle::<<RecordClientReviewWire as RelayCommand>::Result>(
                record_client_review(request).await,
                RecordClientReviewWire::CONFLICT,
            ) {
                review.report(true, review_result_text(&result, k));
                oncommitted.call(result.cursor);
            }
        });
    };
    rsx! {
        ResultRelayRecord { topic_id, relayed, targets, candidates, review, hide_forms, onreview: send,
            onrecover: move |_| { if let Some(request) = review.recover() { send(request); } }
        }
    }
}

/// What was relayed, where that official version stood then and whether it
/// is still the official content; the client's responses to it, never
/// inferred; and, unless a response's outcome is unknown, the response
/// form, otherwise in its place, outside any form, the action that sends
/// the exact retained request again. `hide_forms` withholds the form while
/// the section's result relay command has an unknown outcome.
#[component]
pub(super) fn ResultRelayRecord(
    topic_id: Uuid,
    relayed: ResultRelayWire,
    targets: ClientContextCandidatesWire,
    candidates: Vec<ClientReviewEvidenceCandidateWire>,
    review: Controller<RecordClientReviewWire>,
    hide_forms: bool,
    onreview: EventHandler<RecordClientReviewWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let (review_pending, review_unknown) = progress(review);
    let review_id = review_scope(relayed.result_relay);
    let review_outcome = review.outcome;
    let (k, n) = (relayed.result_relay, relayed.official_version);
    let item = format!("client-result-relay-{k}");
    rsx! {
        li { id: "{item}", "data-record-kind": "result_relayed", "data-relay-currency": currency_attr(relayed.currency), class: "rounded border border-rule p-3",
            p { id: "{item}-kind", "{RESULT_RELAYED_KIND}" }
            p { id: "{item}-version", "Official version {n} · Decision wording v{relayed.wording_version} · Topic v{relayed.official_topic_version}" }
            p { id: "{item}-standing", "{relayed_standing_text(relayed.agreement)}" }
            p { id: "{item}-currency", "{currency_text(n, relayed.currency)}" }
            blockquote { id: "{item}-wording", class: "whitespace-pre-wrap", "{relayed.wording}" }
            p { id: "{item}-conditions", "Conditions: {relayed.conditions.as_deref().unwrap_or(NONE_STATED)}" }
            p { id: "{item}-uncertainty", "Uncertainty: {relayed.uncertainty.as_deref().unwrap_or(NONE_STATED)}" }
            p { id: "{item}-source", "Relay {k}: relayed by {relayed.relayer} · {channel_text(&relayed.channel)} · relayed on {utc_date(relayed.relayed_on_micros)}" }
            p { id: "{item}-recorded", "Recorded at Topic v{relayed.topic_version} · {utc(relayed.recorded_at_micros)}" }
            if let Some(current) = relayed.reviews.last() {
                p { id: "{item}-response", "data-record-kind": "client_review_response", "data-review-outcome": outcome_attr(current.outcome),
                    "Current client response: {outcome_label(current.outcome, n)} (response {current.review}, said on {utc_date(current.source_time_micros)})."
                }
                ol { id: "{item}-reviews", class: "mt-3 flex flex-col gap-3",
                    for said in relayed.reviews.iter() {
                        ReviewRecord { key: "{said.review}", topic_id, official_version: n, currency: relayed.currency, review: said.clone() }
                    }
                }
            } else {
                p { id: "{item}-response", "data-record-kind": "no_client_response", "{NO_CLIENT_RESPONSE}" }
            }
            if !review_unknown && !hide_forms {
                ReviewForm { topic_id, relayed: relayed.clone(), targets, candidates, controller: review, onreview }
            }
            if review_unknown {
                Recovery { unknown: UNKNOWN_TEXT, id: review_id.clone(), wording: REVIEW_RECOVERY, pending: review_pending, onretry: move |_| onrecover.call(()) }
            }
            OutcomeLine { id: review_id, slot: review_outcome }
        }
    }
}

/// One recorded client review response: the client's words and where they
/// came from, its evidence, which official version it is about and whether
/// that is still current, how it replaced or was replaced, and for a
/// non-acceptance what it marked as changed.
#[component]
pub(super) fn ReviewRecord(
    topic_id: Uuid,
    official_version: u64,
    currency: ResultRelayCurrencyWire,
    review: ClientReviewWire,
) -> Element {
    let (n, r) = (official_version, review.review);
    let id = format!("client-review-{r}");
    let evidence = match &review.evidence {
        None => "No evidence material cited.".to_owned(),
        Some(evidence) if !evidence.available => format!(
            "Evidence: “{}” v{} — the material has since been withdrawn or become unavailable.",
            evidence.title, evidence.version
        ),
        Some(evidence) if evidence.current_version != evidence.version => format!(
            "Evidence: “{}” v{} — the material is now v{}.",
            evidence.title, evidence.version, evidence.current_version
        ),
        Some(evidence) => format!("Evidence: “{}” v{}", evidence.title, evidence.version),
    };
    let binding = match currency {
        ResultRelayCurrencyWire::Current => {
            format!("About official version {n}, still the current official content.")
        }
        ResultRelayCurrencyWire::ReconsideredSince {
            reconsideration,
            since_topic_version,
        } => format!("About official version {n}, under reconsideration since Topic v{since_topic_version} (reconsideration {reconsideration})."),
        ResultRelayCurrencyWire::Replaced {
            current_official_version,
        } => format!("Past official version v{n}; current is v{current_official_version}. This response does not review the current official version."),
    };
    let replaces = review
        .replaces
        .as_ref()
        .map(|replaces| match replaces.kind {
            ClientReviewReplacementKindWire::LaterResponse => format!(
                "The client's later response; it replaces response {}.",
                replaces.review
            ),
            ClientReviewReplacementKindWire::Correction => format!(
                "Corrects the record of response {}. Reason: {}",
                replaces.review,
                replaces.reason.as_deref().unwrap_or_default()
            ),
        });
    let replaced = review.replaced_by.map(|later| match later.kind {
        ClientReviewReplacementKindWire::LaterResponse => format!(
            "Replaced by response {}: the client responded again.",
            later.review
        ),
        ClientReviewReplacementKindWire::Correction => format!(
            "Corrected in response {} by the member who recorded it.",
            later.review
        ),
    });
    let acceptance = matches!(
        review.outcome,
        ClientReviewOutcomeWire::Accepted | ClientReviewOutcomeWire::ConditionallyAccepted
    );
    rsx! {
        li { id: "{id}", "data-record-kind": "client_review_response", "data-review-outcome": outcome_attr(review.outcome),
            "data-review-current": "{review.replaced_by.is_none()}", class: "rounded border border-rule p-3",
            p { id: "{id}-kind", "Client review response {r} (the client's words, recorded by the team)" }
            p { id: "{id}-outcome", "{outcome_label(review.outcome, n)}" }
            if let Some(conditions) = &review.conditions {
                p { id: "{id}-conditions", class: "whitespace-pre-wrap", "Conditions the client stated: {conditions}" }
            }
            blockquote { id: "{id}-quote", class: "whitespace-pre-wrap", "{review.quote}" }
            p { id: "{id}-source", "{source_text(&review.speaker, &review.channel, review.source_time_micros)}" }
            p { id: "{id}-recorder", "Recorded by {review.recorder} at Topic v{review.topic_version} · {utc(review.recorded_at_micros)}" }
            p { id: "{id}-evidence", "{evidence}" }
            p { id: "{id}-binding", "{binding}" }
            if let Some(replaces) = replaces {
                p { id: "{id}-replaces", "{replaces}" }
            }
            if let Some(replaced) = replaced {
                p { id: "{id}-replaced", "{replaced}" }
            }
            if acceptance {
                p { id: "{id}-boundary", "The client's acceptance is recorded only for official version {n}. It does not change the team's agreement or the official content." }
            } else if let Some(change) = &review.context_change {
                p { id: "{id}-context", "Changed the existing context at Topic v{change.topic_version}. Marked as changed:" }
                ul { id: "{id}-targets",
                    for (index, target) in change.targets.iter().enumerate() {
                        li { key: "{index}", "{target_text(target)}" }
                    }
                }
                a { id: "{id}-impact", href: "/topics/{topic_id}/impact#impact-change-v{change.topic_version}", "Review the impact (S-09)" }
            } else {
                p { id: "{id}-context", "{NOT_MARKED}" }
            }
        }
    }
}

/// A review draft uses zero to pin the absence of a current response. Retry
/// belongs to the stable relay item, so neither a live read nor Reload can
/// retarget an edited draft; only success or Conflict followed by Reload
/// clears the baseline.
fn pin_review_current(mut retry: Signal<Retry<RecordClientReviewWire>>, current: u64) {
    if retry.peek().draft.is_none() {
        retry.write().drafting(current);
    }
}

/// The response form of one relay, a closed `details`: the outcome with no
/// default, the conditions, the client's words and source, the optional
/// evidence, how a new response relates to the relay's current one and the
/// optional marks. Offered only while no response outcome is unknown.
#[component]
pub(super) fn ReviewForm(
    topic_id: Uuid,
    relayed: ResultRelayWire,
    targets: ClientContextCandidatesWire,
    candidates: Vec<ClientReviewEvidenceCandidateWire>,
    controller: Controller<RecordClientReviewWire>,
    onreview: EventHandler<RecordClientReviewWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let (k, n) = (relayed.result_relay, relayed.official_version);
    let scope = review_scope(k);
    let help = format!("{scope}-help");
    let form_name = format!("Record the client's response to relay {k}");
    let latest = relayed.reviews.last().map_or(0, |review| review.review);
    let baseline = retry.read().draft.unwrap_or(latest);
    let current = (baseline != 0).then_some(baseline);
    let binding = match relayed.currency {
        ResultRelayCurrencyWire::Replaced {
            current_official_version,
        } => format!("A response recorded here binds only to official version {n} as relayed in relay {k}. Official version {n} is a past version; current is v{current_official_version}."),
        ResultRelayCurrencyWire::Current | ResultRelayCurrencyWire::ReconsideredSince { .. } => {
            format!("A response recorded here binds only to official version {n} as relayed in relay {k}.")
        }
    };
    let evidence_options: Vec<(String, String)> = candidates
        .iter()
        .map(|candidate| {
            (
                evidence_value(candidate),
                format!("“{}” v{}", candidate.title, candidate.version),
            )
        })
        .collect();
    let relates_options = current.map(|p| {
        (
            relates_name(p),
            vec![
                (
                    "later_response".to_owned(),
                    "The client responded again".to_owned(),
                ),
                (
                    "correction".to_owned(),
                    format!("Correct the record of response {p}"),
                ),
            ],
        )
    });
    // The submit handler judges against the candidates of this render, the
    // ones on screen.
    let submitted = (targets.clone(), candidates.clone());
    let relayed_on_micros = relayed.relayed_on_micros;
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{form_name}" }
            p { id: "{help}", "{REVIEW_HELP}" }
            p { id: "{scope}-binding", "{binding}" }
            form { "aria-label": "{form_name}", "aria-describedby": "{help} {scope}-binding",
                oninput: move |_| pin_review_current(retry, latest),
                onchange: move |_| pin_review_current(retry, latest),
                onsubmit: move |event| {
                    event.prevent_default();
                    let baseline = retry.peek().draft.unwrap_or(latest);
                    let current = (baseline != 0).then_some(baseline);
                    let context = ReviewContext { current, relayed_on_micros, targets: &submitted.0, candidates: &submitted.1 };
                    let input = match validate_review(&fields.read(), &context) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    let request = retry.write().submit(latest, |baseline| RecordClientReviewWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        result_relay: k,
                        outcome: input.outcome,
                        conditions: input.conditions,
                        quote: input.quote,
                        speaker: input.speaker,
                        channel: input.channel,
                        source_time_micros: input.source_time_micros,
                        evidence: input.evidence,
                        replaces: input.replaces.map(|replacement| match replacement {
                            ClientReviewReplacesRequestWire::LaterResponse { .. } => ClientReviewReplacesRequestWire::LaterResponse { review: baseline },
                            ClientReviewReplacesRequestWire::Correction { reason, .. } => ClientReviewReplacesRequestWire::Correction { review: baseline, reason },
                        }),
                        changes: input.changes,
                    });
                    if let Some(request) = request { onreview.call(request); }
                },
                fieldset { disabled: pending,
                    Choice { name: OUTCOME, options: outcome_options(), fields, errors, scope: scope.clone() }
                    p { id: "{scope}-conditions-help", "Only for an acceptance with conditions." }
                    TextField { name: CONDITIONS_FIELD, fields, errors, scope: scope.clone(), multiline: true }
                    TextField { name: QUOTE, fields, errors, scope: scope.clone(), multiline: true }
                    TextField { name: SPEAKER, fields, errors, scope: scope.clone() }
                    Choice { name: CHANNEL, options: channel_options(), fields, errors, scope: scope.clone() }
                    TextField { name: SAID_ON, fields, errors, scope: scope.clone() }
                    if candidates.is_empty() {
                        p { id: "{scope}-evidence-none", "{NO_EVIDENCE_CANDIDATES}" }
                    } else {
                        ReviewSelect { name: EVIDENCE.to_owned(), empty: NO_EVIDENCE, options: evidence_options, fields, errors, scope: scope.clone() }
                    }
                    if let Some((relates, options)) = relates_options {
                        ReviewSelect { name: relates, empty: "Choose explicitly", options, fields, errors, scope: scope.clone() }
                        TextField { name: REVIEW_REASON, fields, errors, scope: scope.clone(), multiline: true }
                    }
                    ChangesField { scope: scope.clone(), targets, fields, errors, legend_text: REVIEW_CHANGES_LEGEND, help_text: REVIEW_CHANGES_HELP }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record client response" }
                    }
                }
            }
        }
    }
}

/// A select of the response form that the shared `Choice` cannot render:
/// the replacement choice is named after the current response, and the
/// optional evidence starts at "No evidence material" (value `""`) rather
/// than at an explicit choice. The field key is the name.
#[component]
fn ReviewSelect(
    name: String,
    empty: &'static str,
    options: Vec<(String, String)>,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
    scope: String,
) -> Element {
    let current = text(&fields.read(), &name);
    let error = errors.read().get(&name).cloned();
    let error_id = field_error_id(&scope, &name);
    let key = name.clone();
    rsx! {
        label { class: "mt-3 flex flex-col gap-1", "{name}"
            select {
                class: "rounded border border-border-default bg-surface-base p-3", value: "{current}",
                "aria-invalid": error.as_ref().map(|_| "true"),
                "aria-describedby": error.as_ref().map(|_| error_id.clone()),
                onchange: move |event| { fields.write().insert(key.clone(), event.value()); errors.write().remove(&key); },
                option { value: "", "{empty}" }
                for (value, label) in options { option { value: "{value}", "{label}" } }
            }
        }
        if let Some(error) = &error { p { id: "{error_id}", "{error}" } }
    }
}
