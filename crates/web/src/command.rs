// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Shared web command machinery: how a submission failed, client text checks
//! in the server's limits and wording, and the retained request that keeps
//! its command id until the server settles it.
use crate::workbench::Fields;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;

#[cfg(feature = "server")]
pub(crate) fn topic_command_ports(
) -> Result<ideapot_application::TopicCommandPorts<'static>, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::TopicCommandPorts {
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
    })
}

pub(crate) const CONFLICT: &str = "Context changed since you loaded it; reload to compare";
/// The sentence of a refusal that says the topic cannot be reached.
pub(crate) const UNAVAILABLE: &str = "Topic unavailable";
/// What the server says of a topic or record the member may not know, and of
/// a service it cannot reach (request tokens: the screens never show them).
pub(crate) const NOT_FOUND: &str = "not found";
pub(crate) const SERVICE_UNAVAILABLE: &str = "unavailable";

/// How a submission failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Failure {
    /// The server may or may not have recorded it; only the exact retained
    /// request is sent again to confirm.
    Unknown,
    /// Not recorded: the topic or the target changed. The next explicit
    /// reload forgets the command.
    Conflict,
    /// Not recorded, in the server's wording (an unavailable topic says so).
    Rejected(String),
}

pub(crate) fn failure(error: &ServerFnError) -> Failure {
    match error {
        ServerFnError::ServerError { message, .. } => match message.as_str() {
            CONFLICT => Failure::Conflict,
            NOT_FOUND => Failure::Rejected(UNAVAILABLE.into()),
            "Topic workbench unavailable" | SERVICE_UNAVAILABLE => Failure::Unknown,
            other => Failure::Rejected(other.into()),
        },
        _ => Failure::Unknown,
    }
}

// ── Client validation: the server's limits and wording ─────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextProblem {
    Empty,
    Control,
    TooLong,
}

/// Trims and checks emptiness, control characters (a block keeps `\n`) and
/// the character count, in the server's order.
fn checked(text: &str, max_chars: usize, block: bool) -> Result<String, TextProblem> {
    let text = text.trim();
    if text.is_empty() {
        return Err(TextProblem::Empty);
    }
    if text
        .chars()
        .any(|c| c.is_control() && !(block && c == '\n'))
    {
        return Err(TextProblem::Control);
    }
    if text.chars().count() > max_chars {
        return Err(TextProblem::TooLong);
    }
    Ok(text.to_owned())
}

/// Messages for `Empty`, `Control` and `TooLong`.
pub(crate) type Wording = [&'static str; 3];

pub(crate) fn check(
    errors: &mut Fields,
    field: &'static str,
    text: &str,
    max_chars: usize,
    block: bool,
    wording: Wording,
) -> Option<String> {
    match checked(text, max_chars, block) {
        Ok(text) => Some(text),
        Err(problem) => {
            let message = match problem {
                TextProblem::Empty => wording[0],
                TextProblem::Control => wording[1],
                TextProblem::TooLong => wording[2],
            };
            errors.insert(field.into(), message.into());
            None
        }
    }
}

/// [`check`] for a text whose control characters are refused in what was
/// typed, before the shared check trims it (the server's raw-text order);
/// the other refusals are the shared check's.
pub(crate) fn check_original(
    errors: &mut Fields,
    field: &'static str,
    text: &str,
    max_chars: usize,
    block: bool,
    wording: Wording,
) -> Option<String> {
    if ideapot_wire::client_text_has_controls(text, block) {
        errors.insert(field.into(), wording[1].into());
        return None;
    }
    check(errors, field, text, max_chars, block, wording)
}

// ── Command retry: a request keeps its command id until it is settled ─────

pub(crate) trait Command: Clone + PartialEq {
    fn command_id(&self) -> Uuid;
    fn with_command_id(self, command_id: Uuid) -> Self;
}

/// The retained request when the input is unchanged, otherwise a new command.
pub(crate) fn retained<T: Command>(previous: Option<T>, candidate: T) -> T {
    match previous {
        Some(previous) if candidate.clone().with_command_id(previous.command_id()) == previous => {
            previous
        }
        _ => candidate.with_command_id(Uuid::now_v7()),
    }
}

/// A command controller's retained request. A sent request stays until the
/// server confirms it; an unknown outcome is confirmed only by sending that
/// exact request again, and only a conflict lets an explicit reload start a
/// new command at the current version.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Retry<T> {
    pub(crate) request: Option<T>,
    /// The version the input was drafted against.
    pub(crate) draft: Option<u64>,
    pub(crate) pending: bool,
    pub(crate) unknown: bool,
    pub(crate) conflicted: bool,
}

impl<T: Command> Retry<T> {
    pub(crate) fn new() -> Self {
        Self {
            request: None,
            draft: None,
            pending: false,
            unknown: false,
            conflicted: false,
        }
    }

    /// The first edit pins the version the input is drafted against.
    pub(crate) fn drafting(&mut self, version: u64) {
        self.draft = Some(self.draft.unwrap_or(version));
    }

    /// A submission of the new-command form: none while a request is in
    /// flight or its outcome is unknown, otherwise the retained request for
    /// unchanged input or a new command.
    pub(crate) fn submit(&mut self, version: u64, candidate: impl FnOnce(u64) -> T) -> Option<T> {
        if self.pending || self.unknown {
            return None;
        }
        let version = *self.draft.get_or_insert(version);
        let request = retained(self.request.take(), candidate(version));
        self.request = Some(request.clone());
        self.pending = true;
        self.conflicted = false;
        Some(request)
    }

    /// The exact retained request, to confirm an unknown outcome.
    pub(crate) fn recover(&mut self) -> Option<T> {
        if self.pending || !self.unknown {
            return None;
        }
        let request = self.request.clone()?;
        self.pending = true;
        Some(request)
    }

    /// A submission of a form that stays open while an outcome is unknown.
    /// With no unknown outcome it is [`Retry::submit`]. With one, only the
    /// retained request unchanged is sent again (the same command id, to
    /// confirm it); a changed candidate sends nothing and is `Err(Edited)`,
    /// so the earlier request is never replaced before it is confirmed.
    /// `Ok(None)`: a request is in flight.
    pub(crate) fn resubmit(&mut self, version: u64, candidate: T) -> Result<Option<T>, Edited> {
        if !self.unknown {
            return Ok(self.submit(version, |_| candidate));
        }
        let Some(previous) = self.request.clone() else {
            return Err(Edited);
        };
        if candidate.with_command_id(previous.command_id()) != previous {
            return Err(Edited);
        }
        Ok(self.recover())
    }

    pub(crate) fn succeeded(&mut self) {
        *self = Self::new();
    }

    pub(crate) fn failed(&mut self, failure: &Failure) {
        self.pending = false;
        self.unknown = *failure == Failure::Unknown;
        self.conflicted = *failure == Failure::Conflict;
    }

    /// An explicit reload forgets only a conflicted command; an in-flight or
    /// unknown one keeps its exact request.
    pub(crate) fn reloaded(&mut self) {
        if self.conflicted {
            *self = Self::new();
        }
    }
}

/// The input changed while an earlier request's outcome is still unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Edited;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub(crate) seq: u64,
    pub(crate) success: bool,
    pub(crate) text: String,
}

/// A command controller's retained request. The controller stays mounted
/// while its form comes and goes, so a reload, a live change or a lost
/// permission cannot drop it; the reload only forgets a conflicted command.
pub(crate) fn use_retry<T: Command + 'static>(reload_generation: u64) -> Signal<Retry<T>> {
    let mut retry = use_signal(Retry::<T>::new);
    let mut applied = use_signal(|| reload_generation);
    use_effect(use_reactive!(|reload_generation| {
        if *applied.peek() != reload_generation {
            applied.set(reload_generation);
            if retry.peek().conflicted {
                retry.write().reloaded();
            }
        }
    }));
    retry
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecoveryWording {
    pub(crate) reason: &'static str,
    pub(crate) label: &'static str,
    pub(crate) busy: &'static str,
}

/// One command's state: its retained request, its form input and its last
/// result. Created by a component that stays mounted while the form comes
/// and goes.
pub(crate) struct Controller<T: 'static> {
    pub(crate) retry: Signal<Retry<T>>,
    pub(crate) fields: Signal<Fields>,
    pub(crate) errors: Signal<Fields>,
    pub(crate) outcome: Signal<Option<Outcome>>,
    seq: Signal<u64>,
}

impl<T: 'static> Clone for Controller<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Controller<T> {}

impl<T: 'static> PartialEq for Controller<T> {
    fn eq(&self, other: &Self) -> bool {
        self.retry == other.retry
            && self.fields == other.fields
            && self.errors == other.errors
            && self.outcome == other.outcome
            && self.seq == other.seq
    }
}

/// An explicit reload clears the result line and forgets only a conflicted
/// command; an in-flight or unknown request keeps its exact request.
pub(crate) fn use_controller<T: Command + 'static>(reload_generation: u64) -> Controller<T> {
    let controller = Controller {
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

impl<T: Command + 'static> Controller<T> {
    pub(crate) fn report(mut self, success: bool, text: String) {
        let seq = *self.seq.peek() + 1;
        self.seq.set(seq);
        self.outcome.set(Some(Outcome { seq, success, text }));
    }

    /// Clears the previous result before a request is sent.
    pub(crate) fn sending(mut self) {
        self.outcome.set(None);
    }

    /// The exact retained request, to confirm an unknown outcome.
    pub(crate) fn recover(mut self) -> Option<T> {
        self.retry.write().recover()
    }

    /// Settles a sent request: the confirmed result, or `None` after a
    /// definitive failure was reported or an unknown outcome was kept for
    /// confirmation.
    pub(crate) fn settle<R>(mut self, sent: Result<R, ServerFnError>, conflict: &str) -> Option<R> {
        match sent {
            Ok(result) => {
                self.retry.write().succeeded();
                self.fields.write().clear();
                self.errors.write().clear();
                Some(result)
            }
            Err(error) => {
                let failure = failure(&error);
                self.retry.write().failed(&failure);
                if let Some(text) = match &failure {
                    Failure::Conflict => Some(conflict.into()),
                    Failure::Unknown => None,
                    Failure::Rejected(text) => Some(text.clone()),
                } {
                    self.report(false, text);
                }
                None
            }
        }
    }
}

/// Shown while a request's outcome is unknown, outside the form (which is
/// hidden meanwhile), so live changes cannot discard the unconfirmed request
/// or replace it with a different one.
#[component]
pub(crate) fn Recovery(
    id: String,
    wording: RecoveryWording,
    unknown: &'static str,
    pending: bool,
    onretry: EventHandler<MouseEvent>,
) -> Element {
    let reason = format!("{id}-recovery-reason");
    rsx! {
        p { id: "{id}-error", role: "alert", class: "mt-4", "{unknown}" }
        p { id: "{reason}", "{wording.reason}" }
        button { id: "{id}-recovery", r#type: "button", class: "mt-2 rounded border border-rule px-4 py-3", "aria-describedby": "{reason}", disabled: pending, onclick: move |event| onretry.call(event),
            if pending { "{wording.busy}" } else { "{wording.label}" }
        }
    }
}

/// A page read that failed: the alert and the button that reads again.
#[component]
pub(crate) fn LoadFailure(
    text: &'static str,
    retry: &'static str,
    onretry: EventHandler<MouseEvent>,
) -> Element {
    rsx! {
        p { role: "alert", "{text}" }
        button { r#type: "button", onclick: move |event| onretry.call(event), "{retry}" }
    }
}

/// The last result; a new outcome remounts the line so a success takes
/// focus each time.
#[component]
pub(crate) fn OutcomeLine(id: String, slot: Signal<Option<Outcome>>) -> Element {
    rsx! {
        for outcome in slot() {
            OutcomeText { key: "{outcome.seq}", id: id.clone(), outcome }
        }
    }
}

#[component]
fn OutcomeText(id: String, outcome: Outcome) -> Element {
    if outcome.success {
        rsx! {
            p { id: "{id}-result", role: "status", tabindex: "-1",
                onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
                "{outcome.text}"
            }
        }
    } else {
        rsx! { p { id: "{id}-error", role: "alert", "{outcome.text}" } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    struct Say {
        command_id: Uuid,
        text: &'static str,
    }

    impl Command for Say {
        fn command_id(&self) -> Uuid {
            self.command_id
        }
        fn with_command_id(self, command_id: Uuid) -> Self {
            Self { command_id, ..self }
        }
    }

    fn say(text: &'static str) -> Say {
        Say {
            command_id: Uuid::now_v7(),
            text,
        }
    }

    #[test]
    fn an_unknown_outcome_resubmits_only_the_unchanged_request() {
        let mut retry = Retry::<Say>::new();
        let sent = retry
            .resubmit(1, say("hello"))
            .expect("nothing is unconfirmed yet")
            .expect("not in flight");
        retry.failed(&Failure::Unknown);

        // Changed input: nothing is sent and the earlier request stays.
        assert_eq!(retry.resubmit(1, say("changed")), Err(Edited));
        assert_eq!(retry.request, Some(sent.clone()));
        assert!(retry.unknown);

        // The same input again is the very same request, the same command id.
        let again = retry
            .resubmit(1, say("hello"))
            .expect("unchanged input confirms")
            .expect("not in flight");
        assert_eq!(again, sent);
        assert!(retry.pending);

        // While it is in flight another submit sends nothing.
        assert_eq!(retry.resubmit(1, say("hello")), Ok(None));
    }

    #[test]
    fn without_an_unknown_outcome_resubmit_is_submit() {
        let mut retry = Retry::<Say>::new();
        let first = retry
            .resubmit(1, say("hello"))
            .expect("free")
            .expect("not in flight");
        retry.failed(&Failure::Rejected("no".into()));
        // A rejected request is retained for unchanged input and replaced by a
        // new command for changed input.
        let same = retry
            .resubmit(1, say("hello"))
            .expect("free")
            .expect("not in flight");
        assert_eq!(same, first);
        retry.failed(&Failure::Rejected("no".into()));
        let other = retry
            .resubmit(1, say("other"))
            .expect("free")
            .expect("not in flight");
        assert_ne!(other.command_id, first.command_id);
    }
}
