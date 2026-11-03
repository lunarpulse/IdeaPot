// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Reconsideration of an official version: the shared record list (S-08,
//! S-02 official view, S-09), the S-08 panel with its "no change needed"
//! confirmation, and that command's server function.
//!
//! The confirmation's retained request is owned by a controller created in
//! the stable S-08 component, so live updates, a reload or the panel closing
//! never drop it; an unknown outcome is confirmed only by sending that exact
//! request again.
use crate::execution::{check, failure, use_retry, Command, Failure, Retry};
use crate::workbench::{utc, Fields, TextField};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::*;

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn confirm_no_change_needed(
    request: ConfirmNoChangeNeededWire,
) -> Result<NoChangeResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    let state = crate::app_state::app_state();
    let ports = ideapot_application::ReconsiderationPorts {
        commit: state
            .topic_commit
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        reads: state
            .workbench_read
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    };
    let receipt = ideapot_application::confirm_no_change_needed(
        &ports,
        &principal,
        ideapot_application::ConfirmNoChangeRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            reconsideration: request.reconsideration,
            topic_version: request.topic_version,
            reason: request.reason,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(NoChangeResultWire {
        reconsideration: receipt.reconsideration,
        closed: receipt.closed,
        cursor: receipt.cursor,
    })
}

// ── Wording ────────────────────────────────────────────────────────────────

const REASON: &str = "Why no change is needed";
const FORM: &str = "Confirm no change needed";
const SCOPE: &str = "no-change";
const ONLY_RELATED: &str = "Only related members can confirm that no change is needed.";
const HELP: &str = "Confirm only if the causes above do not change the decision, its conditions or its uncertainty. Your reason is visible to every topic member.";
const CONFLICT_TEXT: &str =
    "Not recorded: the topic or the reconsideration changed. Reload the decision and try again.";
const RECOVERY_REASON: &str = "Outcome unknown: your confirmation may or may not have been recorded. Confirm no change needed again to confirm; the same request is reused.";
const RECOVERY_LABEL: &str = "Confirm no change needed again to confirm";
const RECOVERY_BUSY: &str = "Confirming no change needed…";

fn state_attr(status: ReconsiderationStatusWire) -> &'static str {
    match status {
        ReconsiderationStatusWire::Open => "open",
        ReconsiderationStatusWire::NoChangeNeeded => "no_change_needed",
        ReconsiderationStatusWire::Reofficialized => "reofficialized",
    }
}

pub(crate) fn is_open(item: &ReconsiderationWire) -> bool {
    item.status == ReconsiderationStatusWire::Open
}

fn record_heading(item: &ReconsiderationWire) -> String {
    let head = format!(
        "Reconsideration {} of official version {}",
        item.reconsideration, item.official_version
    );
    match (
        item.status,
        item.closed_topic_version,
        item.reofficialized_as,
    ) {
        (ReconsiderationStatusWire::Open, _, _) => {
            format!("{head} — open since Topic v{}", item.opened_topic_version)
        }
        (ReconsiderationStatusWire::NoChangeNeeded, Some(closed), _) => {
            format!("{head} — closed at Topic v{closed}: no change needed")
        }
        (ReconsiderationStatusWire::NoChangeNeeded, None, _) => {
            format!("{head} — closed: no change needed")
        }
        (ReconsiderationStatusWire::Reofficialized, Some(closed), Some(next)) => {
            format!("{head} — closed by official version {next} at Topic v{closed}")
        }
        (ReconsiderationStatusWire::Reofficialized, _, next) => match next {
            Some(next) => format!("{head} — closed by official version {next}"),
            None => format!("{head} — closed by a new official version"),
        },
    }
}

fn opened_line(item: &ReconsiderationWire) -> String {
    format!(
        "Agreed at Topic v{}. Opened at Topic v{} · {}",
        item.agreed_topic_version,
        item.opened_topic_version,
        utc(item.opened_at_micros)
    )
}

fn cause_line(cause: &ReconsiderationCauseWire) -> String {
    let how = if cause.opened {
        "Opened reconsideration"
    } else {
        "Added while open"
    };
    format!("{how} — Topic v{}: {}", cause.topic_version, cause.text)
}

/// `now` is the current topic version; a confirmation at an earlier one does
/// not count.
fn confirmation_line(confirmation: &NoChangeConfirmationWire, now: u64) -> String {
    let line = format!(
        "{}: {} · Topic v{} · {}",
        confirmation.member,
        confirmation.reason,
        confirmation.topic_version,
        utc(confirmation.confirmed_at_micros)
    );
    if confirmation.counts {
        line
    } else {
        format!("{line} — does not count at Topic v{now}")
    }
}

fn tally_line(item: &ReconsiderationWire, now: u64) -> String {
    if item.too_few {
        "Confirming that no change is needed needs at least two related members.".into()
    } else {
        format!(
            "{} of {} related members confirmed at Topic v{now} that no change is needed.",
            item.confirmed, item.required
        )
    }
}

/// The S-08 and S-02 line for an official version that is not the current
/// agreement because the topic moved on without a recorded cause.
pub(crate) fn not_current_line(official_version: u64, agreed_topic_version: u64) -> String {
    format!("Official version {official_version} is no longer the current agreement: the topic changed after Topic v{agreed_topic_version} without a change that opens reconsideration. It stays the official content.")
}

/// The S-08 Officialization line for a closed reconsideration; none while open.
pub(crate) fn closed_line(item: &ReconsiderationWire) -> Option<String> {
    match item.status {
        ReconsiderationStatusWire::Open => None,
        ReconsiderationStatusWire::NoChangeNeeded => Some(no_change_line(item)),
        ReconsiderationStatusWire::Reofficialized => Some(match item.reofficialized_as {
            Some(next) => format!(
                "Reconsideration {} closed when the decision was officialized again as official version {next}.",
                item.reconsideration
            ),
            None => format!(
                "Reconsideration {} closed when the decision was officialized again.",
                item.reconsideration
            ),
        }),
    }
}

/// A reconsideration closed because every related member confirmed that no
/// change is needed.
pub(crate) fn no_change_line(item: &ReconsiderationWire) -> String {
    match item.closed_topic_version {
        Some(closed) => format!(
            "Reconsideration {} closed at Topic v{closed}: every related member confirmed that no change is needed.",
            item.reconsideration
        ),
        None => format!(
            "Reconsideration {}: every related member confirmed that no change is needed.",
            item.reconsideration
        ),
    }
}

fn success_text(result: &NoChangeResultWire) -> String {
    if result.closed {
        format!("No change needed recorded. Reconsideration {} is closed: every related member confirmed that no change is needed.", result.reconsideration)
    } else {
        format!(
            "No change needed recorded. Reconsideration {} stays open until every related member confirms.",
            result.reconsideration
        )
    }
}

/// The failure line: a conflict in this screen's wording, anything else in
/// the server's (an unavailable topic says so). An unknown outcome has no
/// line: its recovery says so.
fn failure_text(failure: &Failure) -> Option<String> {
    match failure {
        Failure::Conflict => Some(CONFLICT_TEXT.into()),
        Failure::Unknown => None,
        Failure::Rejected(text) => Some(text.clone()),
    }
}

/// The server's limits and wording, checked before any request.
fn validate_reason(fields: &Fields) -> Result<String, Fields> {
    let mut errors = Fields::new();
    check(
        &mut errors,
        REASON,
        fields.get(REASON).map_or("", String::as_str),
        1000,
        true,
        [
            "Give a reason why no change is needed.",
            "Remove control characters from the reason.",
            "Keep the reason to 1000 characters or fewer.",
        ],
    )
    .ok_or(errors)
}

impl Command for ConfirmNoChangeNeededWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

// ── Controller: owned by the stable S-08 component ─────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
struct Outcome {
    seq: u64,
    success: bool,
    text: String,
}

/// The "no change needed" command state. Created by the S-08 component, which
/// stays mounted while the panel, its form and the reconsideration itself come
/// and go.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct NoChangeController {
    retry: Signal<Retry<ConfirmNoChangeNeededWire>>,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
    outcome: Signal<Option<Outcome>>,
    seq: Signal<u64>,
}

/// An explicit reload clears the result line and forgets only a conflicted
/// command; an in-flight or unknown request keeps its exact request.
pub(crate) fn use_no_change_controller(reload_generation: u64) -> NoChangeController {
    let controller = NoChangeController {
        retry: use_retry(reload_generation),
        fields: use_signal(Fields::new),
        errors: use_signal(Fields::new),
        outcome: use_signal(|| None),
        seq: use_signal(|| 0),
    };
    let mut applied = use_signal(|| reload_generation);
    use_effect(use_reactive!(|reload_generation| {
        if *applied.peek() != reload_generation {
            applied.set(reload_generation);
            let mut outcome = controller.outcome;
            outcome.set(None);
        }
    }));
    controller
}

impl NoChangeController {
    fn report(mut self, success: bool, text: String) {
        let seq = *self.seq.peek() + 1;
        self.seq.set(seq);
        self.outcome.set(Some(Outcome { seq, success, text }));
    }

    /// Clears the previous result before a request is sent.
    pub(crate) fn sending(mut self) {
        self.outcome.set(None);
    }

    /// The exact retained request, to confirm an unknown outcome.
    pub(crate) fn recover(mut self) -> Option<ConfirmNoChangeNeededWire> {
        self.retry.write().recover()
    }

    /// Settles a sent request and reports its result. Returns whether the
    /// decision should be read again (after a success or a conflict).
    pub(crate) fn settle(mut self, sent: Result<NoChangeResultWire, ServerFnError>) -> bool {
        match sent {
            Ok(result) => {
                self.retry.write().succeeded();
                self.fields.write().clear();
                self.errors.write().clear();
                self.report(true, success_text(&result));
                true
            }
            Err(error) => {
                let failure = failure(&error);
                self.retry.write().failed(&failure);
                if let Some(text) = failure_text(&failure) {
                    self.report(false, text);
                }
                failure == Failure::Conflict
            }
        }
    }
}

// ── Components ─────────────────────────────────────────────────────────────

/// Reconsiderations, newest first, each with its causes and "no change
/// needed" confirmations. `topic_version` is the current topic version.
#[component]
pub fn ReconsiderationRecords(
    prefix: &'static str,
    items: Vec<ReconsiderationWire>,
    topic_version: u64,
) -> Element {
    rsx! {
        ol { id: "{prefix}-reconsiderations", class: "mt-3 flex flex-col gap-4",
            for item in items.iter() {
                li { key: "{item.reconsideration}", id: "{prefix}-reconsideration-{item.reconsideration}", "data-reconsideration-state": state_attr(item.status),
                    "{record_heading(item)}"
                    p { "{opened_line(item)}" }
                    h4 { class: "mt-2 font-semibold", "Causes" }
                    ol { for (index, cause) in item.causes.iter().enumerate() { li { key: "{index}", "data-opened": "{cause.opened}", "{cause_line(cause)}" } } }
                    if !item.confirmations.is_empty() {
                        h4 { class: "mt-2 font-semibold", "No change needed" }
                        ul { for (index, confirmation) in item.confirmations.iter().enumerate() { li { key: "{index}", "{confirmation_line(confirmation, topic_version)}" } } }
                    }
                }
            }
        }
    }
}

/// The S-08 section for the open reconsideration. The form's state belongs to
/// `controller`; `onconfirm` sends from the stable S-08 scope, and the result
/// renders outside this section (`NoChangeOutcome`), which closes with the
/// reconsideration.
#[component]
pub(crate) fn ReconsiderationPanel(
    topic_id: Uuid,
    topic_version: u64,
    item: ReconsiderationWire,
    controller: NoChangeController,
    onconfirm: EventHandler<ConfirmNoChangeNeededWire>,
) -> Element {
    let NoChangeController {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let (pending, unknown) = {
        let retry = retry.read();
        (retry.pending, retry.unknown)
    };
    let r = item.reconsideration;
    let n = item.official_version;
    let a = item.agreed_topic_version;
    rsx! {
        section { id: "decision-reconsideration", "aria-labelledby": "decision-reconsideration-heading", class: "mt-5 rounded border border-rule p-4",
            h3 { id: "decision-reconsideration-heading", class: "font-semibold", "Reconsideration {r} is open for official version {n}" }
            p { id: "decision-reconsideration-status", "A recorded change reached the topic context that official version {n} was agreed in (Topic v{a}). Official version {n} stays recorded as the past agreement and is not deleted; it is not the current agreement while reconsideration is open." }
            h4 { class: "mt-3 font-semibold", "Causes" }
            ol { id: "decision-reconsideration-causes", for (index, cause) in item.causes.iter().enumerate() { li { key: "{index}", "data-opened": "{cause.opened}", "{cause_line(cause)}" } } }
            p { id: "decision-reconsideration-closes", "Reconsideration closes only when every related member explicitly agrees again and the decision is officialized as a new official version, or when every related member confirms at Topic v{topic_version} that no change is needed." }
            h4 { class: "mt-3 font-semibold", "No change needed" }
            p { id: "decision-no-change-tally", "{tally_line(&item, topic_version)}" }
            if !item.confirmations.is_empty() {
                ul { id: "decision-no-change-confirmations", for (index, confirmation) in item.confirmations.iter().enumerate() { li { key: "{index}", "{confirmation_line(confirmation, topic_version)}" } } }
            }
            if item.viewer_confirmed {
                p { "You confirmed at Topic v{topic_version} that no change is needed." }
            } else if !item.viewer_may_confirm {
                p { "{ONLY_RELATED}" }
            } else if !unknown {
                details { class: "mt-4 rounded border border-rule p-4",
                    summary { "{FORM}" }
                    p { id: "no-change-help", "{HELP}" }
                    form { "aria-label": "{FORM}", "aria-describedby": "no-change-help",
                        oninput: move |_| { if retry.peek().draft.is_none() { retry.write().drafting(topic_version); } },
                        onsubmit: move |event| {
                            event.prevent_default();
                            let reason = match validate_reason(&fields.read()) {
                                Ok(reason) => reason,
                                Err(found) => { errors.set(found); return; }
                            };
                            errors.write().clear();
                            let request = retry.write().submit(topic_version, |topic_version| ConfirmNoChangeNeededWire {
                                command_id: Uuid::nil(),
                                topic_id,
                                reconsideration: r,
                                topic_version,
                                reason,
                            });
                            if let Some(request) = request { onconfirm.call(request); }
                        },
                        fieldset { disabled: pending,
                            TextField { name: REASON, fields, errors, scope: SCOPE.to_owned(), multiline: true }
                            button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3", disabled: pending,
                                if pending { "Confirming…" } else { "{FORM}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The result of the last confirmation and, after an unknown outcome, the
/// action that sends the exact retained request again. Rendered right after
/// the panel's place whether or not the reconsideration is still open, so a
/// closing confirmation still reports its result.
#[component]
pub(crate) fn NoChangeOutcome(
    controller: NoChangeController,
    onrecover: EventHandler<()>,
) -> Element {
    let (pending, unknown) = {
        let retry = controller.retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        if unknown {
            p { id: "no-change-recovery-reason", role: "alert", class: "mt-4", "{RECOVERY_REASON}" }
            button { id: "no-change-recovery", r#type: "button", class: "mt-2 rounded border border-rule px-4 py-3", "aria-describedby": "no-change-recovery-reason", disabled: pending, onclick: move |_| onrecover.call(()),
                if pending { "{RECOVERY_BUSY}" } else { "{RECOVERY_LABEL}" }
            }
        }
        for outcome in (controller.outcome)() {
            OutcomeText { key: "{outcome.seq}", outcome }
        }
    }
}

#[component]
fn OutcomeText(outcome: Outcome) -> Element {
    if outcome.success {
        rsx! {
            p { id: "no-change-status", role: "status", tabindex: "-1",
                onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
                "{outcome.text}"
            }
        }
    } else {
        rsx! { p { id: "no-change-error", role: "alert", "{outcome.text}" } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cause(topic_version: u64, opened: bool) -> ReconsiderationCauseWire {
        ReconsiderationCauseWire {
            topic_version,
            text: format!("“Pilot log” changed at Topic v{topic_version}."),
            opened,
        }
    }

    fn confirmation(member: &str, topic_version: u64, counts: bool) -> NoChangeConfirmationWire {
        NoChangeConfirmationWire {
            member: member.into(),
            reason: format!("Mirrored elsewhere by {member}"),
            topic_version,
            confirmed_at_micros: 3_000_000,
            counts,
        }
    }

    fn open(number: u64) -> ReconsiderationWire {
        ReconsiderationWire {
            reconsideration: number,
            official_version: 1,
            agreed_topic_version: 6,
            opened_topic_version: 7,
            opened_at_micros: 2_000_000,
            status: ReconsiderationStatusWire::Open,
            closed_topic_version: None,
            closed_at_micros: None,
            reofficialized_as: None,
            causes: vec![cause(7, true), cause(8, false)],
            confirmations: vec![],
            confirmed: 0,
            required: 2,
            too_few: false,
            viewer_may_confirm: true,
            viewer_confirmed: false,
        }
    }

    fn closed(number: u64, status: ReconsiderationStatusWire) -> ReconsiderationWire {
        ReconsiderationWire {
            status,
            closed_topic_version: Some(8),
            closed_at_micros: Some(4_000_000),
            reofficialized_as: (status == ReconsiderationStatusWire::Reofficialized).then_some(2),
            confirmations: if status == ReconsiderationStatusWire::NoChangeNeeded {
                vec![
                    confirmation("observer", 8, true),
                    confirmation("owner", 8, true),
                ]
            } else {
                vec![]
            },
            confirmed: 2,
            viewer_may_confirm: false,
            ..open(number)
        }
    }

    fn assert_in_order(html: &str, texts: &[&str]) {
        let mut from = 0;
        for text in texts {
            let at = html[from..]
                .find(text)
                .unwrap_or_else(|| panic!("{text} missing after {from}: {html}"));
            from += at + text.len();
        }
    }

    fn assert_quiet(html: &str) {
        for absent in ["<article", "role=\"status\"", "role=\"alert\"", "00000000-"] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[component]
    fn RecordsHarness(items: Vec<ReconsiderationWire>) -> Element {
        rsx! { ReconsiderationRecords { prefix: "official", items, topic_version: 9 } }
    }

    fn render_records(items: Vec<ReconsiderationWire>) -> String {
        let mut dom = VirtualDom::new_with_props(RecordsHarness, RecordsHarnessProps { items });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn records_show_each_state_with_causes_and_confirmations() {
        let mut current = open(3);
        current.confirmations = vec![
            confirmation("owner", 8, false),
            confirmation("observer", 9, true),
        ];
        let html = render_records(vec![
            current,
            closed(2, ReconsiderationStatusWire::NoChangeNeeded),
            closed(1, ReconsiderationStatusWire::Reofficialized),
        ]);
        assert_in_order(
            &html,
            &[
                "<ol id=\"official-reconsiderations\"",
                "<li id=\"official-reconsideration-3\" data-reconsideration-state=\"open\">",
                "Reconsideration 3 of official version 1 — open since Topic v7",
                "<p>Agreed at Topic v6. Opened at Topic v7 · 1970-01-01 00:00:02 UTC</p>",
                "Causes</h4>",
                "<li data-opened=\"true\">Opened reconsideration — Topic v7: “Pilot log” changed at Topic v7.</li>",
                "<li data-opened=\"false\">Added while open — Topic v8: “Pilot log” changed at Topic v8.</li>",
                "No change needed</h4>",
                "<li>owner: Mirrored elsewhere by owner · Topic v8 · 1970-01-01 00:00:03 UTC — does not count at Topic v9</li>",
                "<li>observer: Mirrored elsewhere by observer · Topic v9 · 1970-01-01 00:00:03 UTC</li>",
                "<li id=\"official-reconsideration-2\" data-reconsideration-state=\"no_change_needed\">",
                "Reconsideration 2 of official version 1 — closed at Topic v8: no change needed",
                "<li>observer: Mirrored elsewhere by observer · Topic v8 · 1970-01-01 00:00:03 UTC</li>",
                "<li>owner: Mirrored elsewhere by owner · Topic v8 · 1970-01-01 00:00:03 UTC</li>",
                "<li id=\"official-reconsideration-1\" data-reconsideration-state=\"reofficialized\">",
                "Reconsideration 1 of official version 1 — closed by official version 2 at Topic v8",
            ],
        );
        assert_eq!(html.matches("does not count").count(), 1, "{html}");
        // A reofficialized reconsideration without confirmations has no heading for them.
        let tail = &html[html.find("official-reconsideration-1").unwrap()..];
        assert!(!tail.contains("No change needed"), "{tail}");
        assert_quiet(&html);
    }

    #[test]
    fn closed_and_not_current_lines_use_the_official_and_topic_versions() {
        assert_eq!(closed_line(&open(1)), None);
        assert_eq!(
            closed_line(&closed(1, ReconsiderationStatusWire::NoChangeNeeded)).as_deref(),
            Some("Reconsideration 1 closed at Topic v8: every related member confirmed that no change is needed.")
        );
        assert_eq!(
            closed_line(&closed(1, ReconsiderationStatusWire::Reofficialized)).as_deref(),
            Some("Reconsideration 1 closed when the decision was officialized again as official version 2.")
        );
        assert_eq!(
            not_current_line(1, 6),
            "Official version 1 is no longer the current agreement: the topic changed after Topic v6 without a change that opens reconsideration. It stays the official content."
        );
    }

    #[component]
    fn PanelHarness(
        item: ReconsiderationWire,
        #[props(default)] unknown: bool,
        #[props(default)] outcome: Option<(bool, String)>,
    ) -> Element {
        let mut controller = use_no_change_controller(0);
        use_hook(|| {
            if unknown {
                controller.retry.write().unknown = true;
            }
            if let Some((success, text)) = outcome.clone() {
                controller.report(success, text);
            }
        });
        rsx! {
            ReconsiderationPanel { topic_id: Uuid::from_u128(7), topic_version: 9, item, controller, onconfirm: move |_| {} }
            NoChangeOutcome { controller, onrecover: move |_| {} }
        }
    }

    fn render_panel(
        item: ReconsiderationWire,
        unknown: bool,
        outcome: Option<(bool, String)>,
    ) -> String {
        let mut dom = VirtualDom::new_with_props(
            PanelHarness,
            PanelHarnessProps {
                item,
                unknown,
                outcome,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn the_panel_states_the_reconsideration_causes_closing_rule_and_tally() {
        let mut item = open(1);
        item.confirmations = vec![confirmation("owner", 9, true)];
        item.confirmed = 1;
        let html = render_panel(item, false, None);
        assert_in_order(
            &html,
            &[
                "<section id=\"decision-reconsideration\" aria-labelledby=\"decision-reconsideration-heading\"",
                "<h3 id=\"decision-reconsideration-heading\" class=\"font-semibold\">Reconsideration 1 is open for official version 1</h3>",
                "<p id=\"decision-reconsideration-status\">A recorded change reached the topic context that official version 1 was agreed in (Topic v6). Official version 1 stays recorded as the past agreement and is not deleted; it is not the current agreement while reconsideration is open.</p>",
                "Causes</h4>",
                "<ol id=\"decision-reconsideration-causes\"><li data-opened=\"true\">Opened reconsideration — Topic v7: “Pilot log” changed at Topic v7.</li><li data-opened=\"false\">Added while open — Topic v8: “Pilot log” changed at Topic v8.</li></ol>",
                "<p id=\"decision-reconsideration-closes\">Reconsideration closes only when every related member explicitly agrees again and the decision is officialized as a new official version, or when every related member confirms at Topic v9 that no change is needed.</p>",
                "No change needed</h4>",
                "<p id=\"decision-no-change-tally\">1 of 2 related members confirmed at Topic v9 that no change is needed.</p>",
                "<ul id=\"decision-no-change-confirmations\"><li>owner: Mirrored elsewhere by owner · Topic v9 · 1970-01-01 00:00:03 UTC</li></ul>",
                "<details",
                "<summary>Confirm no change needed</summary>",
                &format!("<p id=\"no-change-help\">{HELP}</p>"),
                "<form aria-label=\"Confirm no change needed\" aria-describedby=\"no-change-help\"",
                "Why no change is needed",
                "<textarea",
                "Confirm no change needed</button>",
            ],
        );
        assert!(!html.contains("<details open"), "{html}");
        assert!(!html.contains("disabled"), "{html}");
        assert!(!html.contains("no-change-recovery"), "{html}");
        assert!(!html.contains(ONLY_RELATED), "{html}");
        assert_quiet(&html);
    }

    #[test]
    fn the_viewer_line_replaces_the_form_when_confirmed_or_not_related() {
        let mut confirmed = open(1);
        confirmed.viewer_confirmed = true;
        confirmed.viewer_may_confirm = false;
        let html = render_panel(confirmed, false, None);
        assert!(
            html.contains("<p>You confirmed at Topic v9 that no change is needed.</p>"),
            "{html}"
        );
        assert!(!html.contains("<details"), "{html}");
        assert!(!html.contains(ONLY_RELATED), "{html}");
        let mut unrelated = open(1);
        unrelated.viewer_may_confirm = false;
        let html = render_panel(unrelated, false, None);
        assert!(html.contains(&format!("<p>{ONLY_RELATED}</p>")), "{html}");
        assert!(!html.contains("<details"), "{html}");
        assert!(!html.contains("<form"), "{html}");
        assert!(html.contains("decision-no-change-tally"), "{html}");
        assert_quiet(&html);
    }

    #[test]
    fn too_few_related_members_replace_the_tally_and_no_confirmations_render_no_list() {
        let mut item = open(1);
        item.too_few = true;
        item.required = 1;
        let html = render_panel(item, false, None);
        assert!(html.contains("<p id=\"decision-no-change-tally\">Confirming that no change is needed needs at least two related members.</p>"), "{html}");
        assert!(!html.contains("related members confirmed at"), "{html}");
        assert!(!html.contains("decision-no-change-confirmations"), "{html}");
    }

    #[test]
    fn results_and_unknown_outcome_recovery_follow_the_panel() {
        let html = render_panel(
            open(1),
            false,
            Some((
                true,
                success_text(&NoChangeResultWire {
                    reconsideration: 1,
                    closed: false,
                    cursor: String::new(),
                }),
            )),
        );
        assert!(html.contains("</section><p id=\"no-change-status\" role=\"status\" tabindex=\"-1\">No change needed recorded. Reconsideration 1 stays open until every related member confirms.</p>"), "{html}");
        let html = render_panel(open(1), false, Some((false, CONFLICT_TEXT.into())));
        assert!(
            html.contains(&format!(
                "</section><p id=\"no-change-error\" role=\"alert\">{CONFLICT_TEXT}</p>"
            )),
            "{html}"
        );
        assert!(!html.contains("no-change-recovery"), "{html}");
        let html = render_panel(open(1), true, None);
        assert!(html.contains(&format!("</section><p id=\"no-change-recovery-reason\" role=\"alert\" class=\"mt-4\">{RECOVERY_REASON}</p>")), "{html}");
        assert!(html.contains("id=\"no-change-recovery\""), "{html}");
        assert!(
            html.contains("aria-describedby=\"no-change-recovery-reason\""),
            "{html}"
        );
        assert!(
            html.contains(&format!(">{RECOVERY_LABEL}</button>")),
            "{html}"
        );
        assert!(
            !html.contains("no-change-error"),
            "an unknown outcome has only its recovery: {html}"
        );
        assert!(
            !html.contains("<form"),
            "an unknown outcome hides the new-command form: {html}"
        );
        assert_eq!(html.matches("<button").count(), 1, "{html}");
        assert!(RECOVERY_REASON.starts_with("Outcome unknown: "));
        assert!(RECOVERY_REASON.ends_with("; the same request is reused."));
        assert_eq!(
            success_text(&NoChangeResultWire { reconsideration: 2, closed: true, cursor: String::new() }),
            "No change needed recorded. Reconsideration 2 is closed: every related member confirmed that no change is needed."
        );
    }

    #[derive(Clone, Copy)]
    struct OwnerProbe {
        open: Signal<bool>,
        controller: Signal<Option<NoChangeController>>,
    }

    /// The S-08 shape: the owner keeps the controller while the panel comes and goes.
    #[component]
    fn OwnerHarness() -> Element {
        let mut probe = use_context::<OwnerProbe>();
        let controller = use_no_change_controller(0);
        use_effect(move || probe.controller.set(Some(controller)));
        rsx! {
            if (probe.open)() {
                ReconsiderationPanel { topic_id: Uuid::from_u128(7), topic_version: 9, item: open(1), controller, onconfirm: move |_| {} }
            }
            NoChangeOutcome { controller, onrecover: move |_| {} }
        }
    }

    fn settle_dom(dom: &mut VirtualDom) {
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
    }

    #[test]
    fn an_unknown_outcome_survives_the_panel_closing_and_resends_the_exact_request() {
        let mut dom = VirtualDom::new(OwnerHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || OwnerProbe {
            open: Signal::new(true),
            controller: Signal::new(None),
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        settle_dom(&mut dom);
        let controller = dom
            .in_runtime(|| *probe.controller.peek())
            .expect("the owner is mounted");
        let sent = dom.in_runtime(|| {
            let mut retry = controller.retry;
            let sent = retry
                .write()
                .submit(9, |topic_version| ConfirmNoChangeNeededWire {
                    command_id: Uuid::nil(),
                    topic_id: Uuid::from_u128(7),
                    reconsideration: 1,
                    topic_version,
                    reason: "Mirrored".into(),
                });
            let reread = controller.settle(Err(ServerFnError::Request(
                dioxus::fullstack::RequestError::Request("offline".into()),
            )));
            assert!(!reread, "an unknown outcome does not read again");
            let mut open = probe.open;
            open.set(false);
            sent
        });
        assert!(sent.is_some());
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("decision-reconsideration"), "{html}");
        assert!(html.contains("id=\"no-change-recovery\""), "{html}");
        dom.in_runtime(|| {
            assert_eq!(controller.recover(), sent, "the exact retained request");
            assert!(controller.settle(Ok(NoChangeResultWire {
                reconsideration: 1,
                closed: true,
                cursor: "c".into(),
            })));
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("no-change-recovery"), "{html}");
        assert!(html.contains("<p id=\"no-change-status\" role=\"status\" tabindex=\"-1\">No change needed recorded. Reconsideration 1 is closed: every related member confirmed that no change is needed.</p>"), "{html}");
    }

    #[test]
    fn failures_keep_the_server_wording_except_conflicts_and_unknown_outcomes() {
        for (message, expected) in [
            (crate::execution::CONFLICT, Some(CONFLICT_TEXT)),
            ("not found", Some("Topic unavailable")),
            ("Topic workbench unavailable", None),
            ("unavailable", None),
            (ONLY_RELATED, Some(ONLY_RELATED)),
            (
                "There is no open reconsideration to confirm.",
                Some("There is no open reconsideration to confirm."),
            ),
            (
                "You already confirmed at this topic version that no change is needed.",
                Some("You already confirmed at this topic version that no change is needed."),
            ),
            (
                "Remove control characters from the reason.",
                Some("Remove control characters from the reason."),
            ),
        ] {
            assert_eq!(
                failure_text(&failure(&ServerFnError::new(message))).as_deref(),
                expected
            );
        }
        assert_eq!(
            failure(&ServerFnError::Request(
                dioxus::fullstack::RequestError::Request("offline".into())
            )),
            Failure::Unknown
        );
    }

    #[test]
    fn the_reason_is_checked_with_the_server_limits_and_wording() {
        let fields = |text: &str| Fields::from([(REASON.into(), text.into())]);
        assert_eq!(
            validate_reason(&fields("  Mirrored\nelsewhere  ")),
            Ok("Mirrored\nelsewhere".into())
        );
        let long = "x".repeat(1001);
        for (text, message) in [
            ("   ", "Give a reason why no change is needed."),
            ("Tab\tinside", "Remove control characters from the reason."),
            (
                long.as_str(),
                "Keep the reason to 1000 characters or fewer.",
            ),
        ] {
            assert_eq!(
                validate_reason(&fields(text)),
                Err(Fields::from([(REASON.into(), message.into())]))
            );
        }
        assert_eq!(
            validate_reason(&fields(&"x".repeat(1000))).map(|r| r.len()),
            Ok(1000)
        );
        assert!(validate_reason(&Fields::new()).is_err());
    }

    #[test]
    fn the_same_input_keeps_its_command_id_until_settled_and_an_unknown_one_is_resent_exactly() {
        let request = |reason: &str, topic_version: u64| ConfirmNoChangeNeededWire {
            command_id: Uuid::nil(),
            topic_id: Uuid::from_u128(7),
            reconsideration: 1,
            topic_version,
            reason: reason.into(),
        };
        let mut retry = Retry::<ConfirmNoChangeNeededWire>::new();
        retry.drafting(9);
        let first = retry.submit(10, |v| request("Mirrored", v)).expect("sent");
        assert_eq!(
            first.topic_version, 9,
            "the version the input was drafted against"
        );
        assert_ne!(first.command_id, Uuid::nil());
        retry.failed(&Failure::Rejected("Topic unavailable".into()));
        let again = retry.submit(10, |v| request("Mirrored", v)).expect("sent");
        assert_eq!(again, first);
        retry.failed(&Failure::Unknown);
        assert_eq!(retry.submit(10, |v| request("Other", v)), None);
        retry.reloaded();
        assert_eq!(
            retry.recover(),
            Some(first.clone()),
            "a reload keeps an unknown request"
        );
        retry.failed(&Failure::Rejected("Topic unavailable".into()));
        let changed = retry.submit(10, |v| request("Other", v)).expect("sent");
        assert_ne!(changed.command_id, first.command_id);
        retry.failed(&Failure::Conflict);
        retry.reloaded();
        assert_eq!(
            retry,
            Retry::new(),
            "only a conflict lets a reload start over"
        );
    }
}
