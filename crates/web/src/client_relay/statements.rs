// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;

/// One client statement as S-11 shows it, the same for an answer and an
/// opinion: its current wording, how it came to be current and what the
/// team made of it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Statement {
    pub(super) kind: ClientStatementKindWire,
    pub(super) statement: u64,
    /// The current wording version.
    pub(super) version: u64,
    pub(super) quote: String,
    pub(super) speaker: String,
    pub(super) channel: ClientChannelWire,
    pub(super) source_time_micros: i64,
    pub(super) recorder: String,
    pub(super) topic_version: u64,
    pub(super) recorded_at_micros: i64,
    pub(super) context_change: Option<ClientContextChangeWire>,
    pub(super) interpretations: Vec<ClientInterpretationWire>,
    pub(super) corrections: Vec<ClientCorrectionWire>,
    pub(super) superseded_by: Option<u64>,
    pub(super) supersedes: Option<ClientSupersedesWire>,
}

impl Statement {
    pub(super) fn answer(said: &ClientAnswerWire) -> Self {
        Self {
            kind: ClientStatementKindWire::Answer,
            statement: said.statement,
            version: said.version(),
            quote: said.quote.clone(),
            speaker: said.speaker.clone(),
            channel: said.channel,
            source_time_micros: said.source_time_micros,
            recorder: said.recorder.clone(),
            topic_version: said.topic_version,
            recorded_at_micros: said.recorded_at_micros,
            context_change: said.context_change.clone(),
            interpretations: said.interpretations.clone(),
            corrections: said.corrections.clone(),
            superseded_by: said.superseded_by,
            supersedes: said.supersedes,
        }
    }

    pub(super) fn opinion(said: &ClientOpinionWire) -> Self {
        Self {
            kind: ClientStatementKindWire::Opinion,
            statement: said.statement,
            version: said.version(),
            quote: said.quote.clone(),
            speaker: said.speaker.clone(),
            channel: said.channel,
            source_time_micros: said.source_time_micros,
            recorder: said.recorder.clone(),
            topic_version: said.topic_version,
            recorded_at_micros: said.recorded_at_micros,
            context_change: said.context_change.clone(),
            interpretations: said.interpretations.clone(),
            corrections: said.corrections.clone(),
            superseded_by: said.superseded_by,
            supersedes: said.supersedes,
        }
    }

    /// The current wording, what a correction starts from.
    pub(super) fn wording(&self) -> ClientWordingWire {
        ClientWordingWire {
            version: self.version,
            quote: self.quote.clone(),
            speaker: self.speaker.clone(),
            channel: self.channel,
            source_time_micros: self.source_time_micros,
        }
    }
}

fn kind_attr(kind: ClientStatementKindWire) -> &'static str {
    match kind {
        ClientStatementKindWire::Answer => "client_answer",
        ClientStatementKindWire::Opinion => "client_opinion",
    }
}

/// Whether the recorder marked the statement as changing the existing
/// context.
fn context_attr(change: Option<&ClientContextChangeWire>) -> &'static str {
    if change.is_some() {
        "marked"
    } else {
        "unmarked"
    }
}

/// Whether the client later said something different instead.
fn state_attr(superseded_by: Option<u64>) -> &'static str {
    if superseded_by.is_some() {
        "superseded"
    } else {
        "current"
    }
}

pub(super) fn source_text(
    speaker: &str,
    channel: &ClientChannelWire,
    source_time_micros: i64,
) -> String {
    format!(
        "Said by {speaker} · {} · said on {}",
        channel_text(channel),
        utc_date(source_time_micros)
    )
}

fn correct_scope(statement: u64) -> String {
    format!("client-statement-{statement}-correct")
}

fn later_scope(statement: u64) -> String {
    format!("client-statement-{statement}-later")
}

/// The wording a correction draft started from. A clean draft (nothing
/// retained, the fields as they started) follows the current wording, so
/// the form starts from what is on screen; a draft being edited, sent or
/// awaiting confirmation keeps its own, so neither a live update nor a
/// reload changes what "nothing to correct" compares with. A confirmed
/// correction or a reload after a conflict starts over from the current
/// wording.
pub(super) fn use_correction_baseline(
    correct: Controller<CorrectClientStatementWire>,
    current: ClientWordingWire,
) -> Signal<Option<ClientWordingWire>> {
    let baseline = use_signal(|| None::<ClientWordingWire>);
    use_effect(use_reactive!(|current| {
        let retained = correct.retry.read().request.is_some();
        let clean = baseline
            .read()
            .as_ref()
            .is_none_or(|drafted| *correct.fields.read() == wording_fields(drafted));
        if !retained && clean && baseline.peek().as_ref() != Some(&current) {
            let (mut fields, mut drafted) = (correct.fields, baseline);
            fields.set(wording_fields(&current));
            drafted.set(Some(current));
        }
    }));
    baseline
}

/// Settles a sent correction. A confirmed correction lets the next draft
/// start from the corrected wording; a conflict lets the reload that
/// forgets the command adopt the current wording.
pub(super) fn settle_correction(
    correct: Controller<CorrectClientStatementWire>,
    baseline: Signal<Option<ClientWordingWire>>,
    sent: Result<ClientCorrectionResultWire, ServerFnError>,
) -> Option<ClientCorrectionResultWire> {
    let settled = correct.settle::<<CorrectClientStatementWire as RelayCommand>::Result>(
        sent,
        CorrectClientStatementWire::CONFLICT,
    );
    if settled.is_some() || correct.retry.peek().conflicted {
        let mut baseline = baseline;
        baseline.set(None);
    }
    settled
}

/// One statement. It owns the statement's correction and later-statement
/// commands, keyed by the statement number (statements are never removed,
/// a superseded one stays listed), so a request in flight still reports its
/// result and an unknown outcome keeps its recovery through live updates,
/// reloads and the statement becoming superseded. `hide_forms` withholds
/// its forms (never its controllers, recoveries or result lines) while a
/// command of the question it answers has an unknown outcome.
#[component]
pub(super) fn StatementItem(
    topic_id: Uuid,
    said: Statement,
    targets: ClientContextCandidatesWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
    #[props(default)] hide_forms: bool,
) -> Element {
    let correct = use_controller::<CorrectClientStatementWire>(reload_generation);
    let later = use_controller::<SupersedeClientStatementWire>(reload_generation);
    let baseline = use_correction_baseline(correct, said.wording());
    let send_correct = move |request: CorrectClientStatementWire| {
        correct.sending();
        spawn(async move {
            let sent = correct_client_statement(request).await;
            if let Some(result) = settle_correction(correct, baseline, sent) {
                correct.report(true, corrected_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    let send_later = move |request: SupersedeClientStatementWire| {
        later.sending();
        spawn(async move {
            if let Some(result) = later
                .settle::<<SupersedeClientStatementWire as RelayCommand>::Result>(
                    supersede_client_statement(request).await,
                    SupersedeClientStatementWire::CONFLICT,
                )
            {
                later.report(true, later_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    rsx! {
        StatementRecord { topic_id, said, targets, correct, baseline,
            oncorrect: send_correct, onrecovercorrect: move |_| { if let Some(request) = correct.recover() { send_correct(request); } },
            later, onlater: send_later, onrecoverlater: move |_| { if let Some(request) = later.recover() { send_later(request); } },
            hide_forms
        }
    }
}

/// The statement's lines: its kind label, how it stands to the statements
/// before and after it, the client's current words and where they came
/// from, every correction with the wording it replaced, the marks, the
/// team's interpretations, then its two commands.
#[component]
pub(super) fn StatementRecord(
    topic_id: Uuid,
    said: Statement,
    targets: ClientContextCandidatesWire,
    correct: Controller<CorrectClientStatementWire>,
    baseline: Signal<Option<ClientWordingWire>>,
    oncorrect: EventHandler<CorrectClientStatementWire>,
    onrecovercorrect: EventHandler<()>,
    later: Controller<SupersedeClientStatementWire>,
    onlater: EventHandler<SupersedeClientStatementWire>,
    onrecoverlater: EventHandler<()>,
    #[props(default)] hide_forms: bool,
) -> Element {
    let s = said.statement;
    let id = format!("client-statement-{s}");
    let change = said.context_change.as_ref();
    let impact = crate::impact::impact_href(topic_id);
    rsx! {
        li { id: "{id}", "data-record-kind": kind_attr(said.kind), "data-context-change": context_attr(change), "data-statement-version": "{said.version}", "data-statement-state": state_attr(said.superseded_by), class: "rounded border border-rule p-3",
            p { id: "{id}-kind", "{statement_label(said.kind)}" }
            if let Some(n) = said.superseded_by {
                p { id: "{id}-superseded", "data-record-kind": "superseded_client_statement", "Superseded: the client later said something different (statement {n}). This record is kept as what the client said earlier." }
                a { id: "{id}-superseded-link", class: "block underline", href: "#client-statement-{n}", "Go to statement {n}" }
            }
            if let Some(earlier) = said.supersedes {
                p { id: "{id}-supersedes", "Supersedes statement {earlier.statement}: the client later said this instead." }
                a { id: "{id}-supersedes-link", class: "block underline", href: "#client-statement-{earlier.statement}", "Go to statement {earlier.statement}" }
                if let Some(t) = earlier.context_topic_version {
                    p { id: "{id}-supersedes-context", "Recording it advanced the existing context at Topic v{t}." }
                    a { id: "{id}-supersedes-impact", class: "block underline", href: "{impact}#impact-change-v{t}", "{crate::impact::REVIEW_IMPACT}" }
                }
            }
            blockquote { id: "{id}-quote", class: "whitespace-pre-wrap", "{said.quote}" }
            p { id: "{id}-source", "{source_text(&said.speaker, &said.channel, said.source_time_micros)}" }
            p { id: "{id}-recorder", "Recorded by {said.recorder} at Topic v{said.topic_version} · {utc(said.recorded_at_micros)}" }
            if !said.corrections.is_empty() {
                p { id: "{id}-corrected", "data-record-kind": "corrected_client_statement", "Corrected record: wording v{said.version} is current. Earlier wording is kept below." }
                h4 { id: "{id}-corrections-heading", class: "mt-3 font-semibold", "{CORRECTIONS_HEADING}" }
                ol { id: "{id}-corrections", class: "mt-2 flex flex-col gap-2",
                    for correction in said.corrections.iter() {
                        {
                            let item = format!("{id}-correction-{}", correction.version);
                            let previous = &correction.previous;
                            rsx! {
                                li { key: "{correction.version}", id: "{item}", class: "rounded border border-rule p-3",
                                    p { id: "{item}-by", "Wording v{correction.version} replaced v{previous.version} · corrected by {correction.corrected_by} · {utc(correction.corrected_at_micros)}" }
                                    p { id: "{item}-reason", class: "whitespace-pre-wrap", "Reason: {correction.reason}" }
                                    p { "Earlier wording (v{previous.version}):" }
                                    blockquote { id: "{item}-previous-quote", class: "whitespace-pre-wrap", "{previous.quote}" }
                                    p { id: "{item}-previous-source", "{source_text(&previous.speaker, &previous.channel, previous.source_time_micros)}" }
                                    if let Some(t) = correction.context_topic_version {
                                        p { id: "{item}-context", "This correction advanced the existing context at Topic v{t}." }
                                        a { id: "{item}-impact", class: "block underline", href: "{impact}#impact-change-v{t}", "{crate::impact::REVIEW_IMPACT}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            match change {
                None => rsx! { p { id: "{id}-context", "{NOT_MARKED}" } },
                Some(change) => rsx! {
                    p { id: "{id}-context", "Changed the existing context at Topic v{change.topic_version}. Marked as changed:" }
                    ul { id: "{id}-targets",
                        for (index, target) in change.targets.iter().enumerate() { li { key: "{index}", "{target_text(target)}" } }
                    }
                    a { id: "{id}-impact", class: "block underline", href: "{impact}#impact-change-v{change.topic_version}", "{crate::impact::REVIEW_IMPACT}" }
                },
            }
            Interpretations { topic_id, statement: s, version: said.version, interpretations: said.interpretations.clone() }
            CorrectCommand { topic_id, said: said.clone(), controller: correct, baseline, oncorrect, onrecover: onrecovercorrect, hide_forms }
            LaterCommand { topic_id, statement: s, superseded: said.superseded_by.is_some(), targets, controller: later, onlater, onrecover: onrecoverlater, hide_forms }
        }
    }
}

/// The claims that currently cite one statement, in the order they were
/// recorded, each with its fixed label, its text, its state, author and
/// version, whether it cites an earlier wording, and its record on S-02.
#[component]
fn Interpretations(
    topic_id: Uuid,
    statement: u64,
    // The statement's current wording version.
    version: u64,
    interpretations: Vec<ClientInterpretationWire>,
) -> Element {
    let id = format!("client-statement-{statement}");
    rsx! {
        h4 { id: "{id}-interpretations-heading", class: "mt-3 font-semibold", "{INTERPRETATIONS_HEADING}" }
        if interpretations.is_empty() {
            p { id: "{id}-interpretations-none", "data-record-kind": "no_team_interpretation", "{NO_INTERPRETATION}" }
        } else {
            ul { id: "{id}-interpretations", class: "mt-2 flex flex-col gap-2",
                for (index, interpretation) in interpretations.iter().enumerate() {
                    {
                        let item = format!("{id}-interpretation-{}", index + 1);
                        rsx! {
                            li { key: "{interpretation.claim_id}", id: "{item}", "data-record-kind": "team_interpretation", class: "rounded border border-rule p-3",
                                p { id: "{item}-label", "{TEAM_INTERPRETATION}" }
                                p { id: "{item}-text", class: "whitespace-pre-wrap", "{interpretation.text}" }
                                p { id: "{item}-by", "{interpretation.state} · Written by {interpretation.author} · claim v{interpretation.version}" }
                                if let Some(cited) = interpretation.cited_version {
                                    p { id: "{item}-stale", "This interpretation cites wording v{cited}; the statement is now at wording v{version}." }
                                }
                                a { id: "{item}-claim", class: "block underline", href: "{claim_href(topic_id, interpretation.claim_id)}", "{OPEN_CLAIM}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The correction form of every statement, and after an unknown outcome, in
/// its place, the action that sends the exact retained request again.
#[component]
fn CorrectCommand(
    topic_id: Uuid,
    said: Statement,
    controller: Controller<CorrectClientStatementWire>,
    baseline: Signal<Option<ClientWordingWire>>,
    oncorrect: EventHandler<CorrectClientStatementWire>,
    onrecover: EventHandler<()>,
    #[props(default)] hide_forms: bool,
) -> Element {
    let scope = correct_scope(said.statement);
    let (pending, unknown) = {
        let retry = controller.retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        if !unknown && !hide_forms {
            CorrectForm { topic_id, said, controller, baseline, oncorrect }
        }
        if unknown {
            Recovery { unknown: UNKNOWN_TEXT, id: scope.clone(), wording: CORRECT_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
        }
        OutcomeLine { id: scope, slot: controller.outcome }
    }
}

#[component]
fn CorrectForm(
    topic_id: Uuid,
    said: Statement,
    controller: Controller<CorrectClientStatementWire>,
    baseline: Signal<Option<ClientWordingWire>>,
    oncorrect: EventHandler<CorrectClientStatementWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let statement = said.statement;
    let scope = correct_scope(statement);
    let help = format!("{scope}-help");
    // A draft without its own baseline compares with the wording on screen.
    let current = said.wording();
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{CORRECT_FORM}" }
            p { id: "{help}", "{correct_help(&said.recorder)}" }
            form { "aria-label": "{CORRECT_FORM}", "aria-describedby": "{help}",
                onsubmit: move |event| {
                    event.prevent_default();
                    let drafted = baseline.peek().clone().unwrap_or_else(|| current.clone());
                    let input = match validate_correction(&fields.read(), &drafted) {
                        Ok(input) => input,
                        Err(CorrectionRefusal::Fields(found)) => { errors.set(found); return; }
                        Err(CorrectionRefusal::Unchanged) => {
                            errors.write().clear();
                            controller.report(false, NOTHING_TO_CORRECT.into());
                            return;
                        }
                    };
                    errors.write().clear();
                    // The wording version the draft started from; a retained
                    // request keeps its own.
                    let request = retry.write().submit(drafted.version, |version| CorrectClientStatementWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        statement,
                        version,
                        quote: input.quote,
                        speaker: input.speaker,
                        channel: input.channel,
                        source_time_micros: input.source_time_micros,
                        reason: input.reason,
                    });
                    if let Some(request) = request { oncorrect.call(request); }
                },
                fieldset { disabled: pending,
                    TextField { name: QUOTE, fields, errors, scope: scope.clone(), multiline: true }
                    TextField { name: SPEAKER, fields, errors, scope: scope.clone() }
                    Choice { name: CHANNEL, options: channel_options(), fields, errors, scope: scope.clone() }
                    TextField { name: SAID_ON, fields, errors, scope: scope.clone() }
                    TextField { name: REASON, fields, errors, scope: scope.clone(), multiline: true }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Correcting…" } else { "Correct record" }
                    }
                }
            }
        }
    }
}

/// The later-statement form of a statement that is still current, and after
/// an unknown outcome the action that sends the exact retained request
/// again; that action stays when the statement became superseded meanwhile.
#[component]
fn LaterCommand(
    topic_id: Uuid,
    statement: u64,
    superseded: bool,
    targets: ClientContextCandidatesWire,
    controller: Controller<SupersedeClientStatementWire>,
    onlater: EventHandler<SupersedeClientStatementWire>,
    onrecover: EventHandler<()>,
    #[props(default)] hide_forms: bool,
) -> Element {
    let scope = later_scope(statement);
    let (pending, unknown) = {
        let retry = controller.retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        if !unknown && !superseded && !hide_forms {
            LaterForm { topic_id, statement, targets, controller, onlater }
        }
        if unknown {
            Recovery { unknown: UNKNOWN_TEXT, id: scope.clone(), wording: LATER_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
        }
        OutcomeLine { id: scope, slot: controller.outcome }
    }
}

#[component]
fn LaterForm(
    topic_id: Uuid,
    statement: u64,
    targets: ClientContextCandidatesWire,
    controller: Controller<SupersedeClientStatementWire>,
    onlater: EventHandler<SupersedeClientStatementWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let scope = later_scope(statement);
    let help = format!("{scope}-help");
    // The submit handler marks from the candidates of this render, the ones
    // on screen.
    let submitted_targets = targets.clone();
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{LATER_FORM}" }
            p { id: "{help}", "{later_help(statement)}" }
            form { "aria-label": "{LATER_FORM}", "aria-describedby": "{help}",
                onsubmit: move |event| {
                    event.prevent_default();
                    let input = match validate_answer(&fields.read(), &submitted_targets) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    // A later statement has no version of its own: the request
                    // is fixed by its input, its marks at the versions on screen.
                    let request = retry.write().submit(0, |_| SupersedeClientStatementWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        supersedes: statement,
                        quote: input.quote,
                        speaker: input.speaker,
                        channel: input.channel,
                        source_time_micros: input.source_time_micros,
                        changes: input.changes,
                    });
                    if let Some(request) = request { onlater.call(request); }
                },
                fieldset { disabled: pending,
                    StatementFields { scope, targets, fields, errors }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record later statement" }
                    }
                }
            }
        }
    }
}

/// The optional marks: what the client's words change, from this topic's
/// claims, invariants and decision, sent at the versions on screen. A
/// client review response names its own legend and help; statements keep
/// the defaults.
#[component]
pub(super) fn ChangesField(
    scope: String,
    targets: ClientContextCandidatesWire,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
    #[props(default = CHANGES_LEGEND)] legend_text: &'static str,
    #[props(default = CHANGES_HELP)] help_text: &'static str,
) -> Element {
    let id = format!("{scope}-changes");
    let help = format!("{id}-help");
    let described = if errors.read().contains_key(CHANGES) {
        format!("{help} {}", field_error_id(&scope, CHANGES))
    } else {
        help.clone()
    };
    let listed = candidates(&targets);
    rsx! {
        fieldset { id: "{id}", class: "mt-3 rounded border border-rule p-3", "aria-describedby": "{described}",
            legend { "{legend_text}" }
            p { id: "{help}", "{help_text}" }
            if listed.is_empty() {
                p { id: "{id}-none", "{NO_CANDIDATES}" }
            } else {
                ul {
                    for candidate in listed {
                        li { key: "{candidate.key}",
                            label { class: "block",
                                input { r#type: "checkbox", checked: fields.read().contains_key(&candidate.key), onchange: {
                                    let key = candidate.key.clone();
                                    move |event: Event<FormData>| {
                                        if event.checked() {
                                            fields.write().insert(key.clone(), "marked".into());
                                        } else {
                                            fields.write().remove(&key);
                                        }
                                        errors.write().remove(CHANGES);
                                    }
                                } }
                                "{candidate.label}"
                            }
                        }
                    }
                }
            }
            FieldError { name: CHANGES, errors, scope }
        }
    }
}

/// The channel choices, by their wire value and their label.
pub(super) fn channel_options() -> Vec<(String, String)> {
    CHANNELS
        .iter()
        .map(|channel| {
            (
                channel_value(channel).to_owned(),
                channel_text(channel).to_owned(),
            )
        })
        .collect()
}

/// The inputs an answer, an opinion and a later statement share: the
/// client's words, who said it, the channel, the date and the optional
/// marks.
#[component]
fn StatementFields(
    scope: String,
    targets: ClientContextCandidatesWire,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
) -> Element {
    rsx! {
        TextField { name: QUOTE, fields, errors, scope: scope.clone(), multiline: true }
        TextField { name: SPEAKER, fields, errors, scope: scope.clone() }
        Choice { name: CHANNEL, options: channel_options(), fields, errors, scope: scope.clone() }
        TextField { name: SAID_ON, fields, errors, scope: scope.clone() }
        ChangesField { scope, targets, fields, errors }
    }
}

#[component]
pub(super) fn AnswerForm(
    topic_id: Uuid,
    question: u64,
    targets: ClientContextCandidatesWire,
    controller: Controller<RecordClientAnswerWire>,
    onanswer: EventHandler<RecordClientAnswerWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let scope = answer_scope(question);
    let help = format!("client-question-{question}-answer-help");
    let form_name = answer_form(question);
    // The submit handler marks from the candidates of this render, the ones
    // on screen.
    let submitted_targets = targets.clone();
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{form_name}" }
            p { id: "{help}", "{ANSWER_HELP}" }
            form { "aria-label": "{form_name}", "aria-describedby": "{help}",
                onsubmit: move |event| {
                    event.prevent_default();
                    let input = match validate_answer(&fields.read(), &submitted_targets) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    // An answer has no version of its own: the request is fixed
                    // by its input, its marks at the versions on screen.
                    let request = retry.write().submit(0, |_| RecordClientAnswerWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        question,
                        quote: input.quote,
                        speaker: input.speaker,
                        channel: input.channel,
                        source_time_micros: input.source_time_micros,
                        changes: input.changes,
                    });
                    if let Some(request) = request { onanswer.call(request); }
                },
                fieldset { disabled: pending,
                    StatementFields { scope, targets, fields, errors }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record answer" }
                    }
                }
            }
        }
    }
}

/// The opinion form, and after an unknown outcome, in its place, the action
/// that sends the exact retained request again.
#[component]
pub(super) fn OpinionCommand(
    topic_id: Uuid,
    targets: ClientContextCandidatesWire,
    controller: Controller<RecordClientOpinionWire>,
    onopinion: EventHandler<RecordClientOpinionWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let (pending, unknown) = {
        let retry = controller.retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        if !unknown {
            OpinionForm { topic_id, targets, controller, onopinion }
        }
        if unknown {
            Recovery { unknown: UNKNOWN_TEXT, id: OPINION_SCOPE.to_owned(), wording: OPINION_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
        }
        OutcomeLine { id: OPINION_SCOPE.to_owned(), slot: controller.outcome }
    }
}

#[component]
fn OpinionForm(
    topic_id: Uuid,
    targets: ClientContextCandidatesWire,
    controller: Controller<RecordClientOpinionWire>,
    onopinion: EventHandler<RecordClientOpinionWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let help = format!("{OPINION_SCOPE}-help");
    // The submit handler marks from the candidates of this render, the ones
    // on screen.
    let submitted_targets = targets.clone();
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{OPINION_FORM}" }
            p { id: "{help}", "{OPINION_HELP}" }
            form { "aria-label": "{OPINION_FORM}", "aria-describedby": "{help}",
                onsubmit: move |event| {
                    event.prevent_default();
                    let input = match validate_answer(&fields.read(), &submitted_targets) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    // An opinion has no version of its own: the request is
                    // fixed by its input, its marks at the versions on screen.
                    let request = retry.write().submit(0, |_| RecordClientOpinionWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        quote: input.quote,
                        speaker: input.speaker,
                        channel: input.channel,
                        source_time_micros: input.source_time_micros,
                        changes: input.changes,
                    });
                    if let Some(request) = request { onopinion.call(request); }
                },
                fieldset { disabled: pending,
                    StatementFields { scope: OPINION_SCOPE.to_owned(), targets, fields, errors }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record opinion" }
                    }
                }
            }
        }
    }
}
