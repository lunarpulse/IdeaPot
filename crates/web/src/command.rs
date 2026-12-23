// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Shared web command machinery: how a submission failed and the retained
//! request that keeps its command id until the server settles it.
use crate::i18n::Msg;
use crate::refusal::{rejection_of, Rejection};
use crate::workbench::Fields;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::MessageCodeWire;

#[cfg(feature = "server")]
pub(crate) fn topic_command_ports(
) -> Result<ideapot_application::TopicCommandPorts<'static>, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::TopicCommandPorts {
        commit: state
            .topic_commit
            .as_deref()
            .ok_or_else(crate::refusal::unavailable)?,
        reads: state
            .workbench_read
            .as_deref()
            .ok_or_else(crate::refusal::unavailable)?,
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    })
}

/// How a submission failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Failure {
    /// The server may or may not have recorded it; only the exact retained
    /// request is sent again to confirm.
    Unknown,
    /// Not recorded: the topic or the target changed. The next explicit
    /// reload forgets the command.
    Conflict,
    /// Not recorded, for the refusal's code (an unavailable topic says so).
    Rejected(Rejection),
}

/// A server refusal that carries no coded details (an older server's bare
/// sentence) says nothing about whether the command was recorded: its outcome
/// is unknown. A coded payload is definite, a code this build does not know
/// included (the generic refusal), and so is a 401 from the auth layer.
pub(crate) fn failure(error: &ServerFnError) -> Failure {
    if !matches!(
        error,
        ServerFnError::ServerError {
            details: Some(_),
            ..
        } | ServerFnError::ServerError { code: 401, .. }
    ) {
        return Failure::Unknown;
    }
    let rejection = rejection_of(error);
    match rejection.code() {
        Some(MessageCodeWire::ContextChanged) => Failure::Conflict,
        Some(MessageCodeWire::Unavailable) => Failure::Unknown,
        _ => Failure::Rejected(rejection),
    }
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
    /// A refusal the catalog words in the screen's locale; `text` is then
    /// empty.
    pub(crate) refusal: Option<Rejection>,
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
        self.outcome.set(Some(Outcome {
            seq,
            success,
            text,
            refusal: None,
        }));
    }

    /// Reports a refusal; the line words it from the catalog.
    pub(crate) fn refuse(mut self, refusal: Rejection) {
        let seq = *self.seq.peek() + 1;
        self.seq.set(seq);
        self.outcome.set(Some(Outcome {
            seq,
            success: false,
            text: String::new(),
            refusal: Some(refusal),
        }));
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
    pub(crate) fn settle<R>(mut self, sent: Result<R, ServerFnError>) -> Option<R> {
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
                match &failure {
                    Failure::Conflict => {
                        self.refuse(Rejection::of(MessageCodeWire::ContextChanged))
                    }
                    Failure::Unknown => {}
                    Failure::Rejected(refusal) => self.refuse(*refusal),
                }
                None
            }
        }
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
    let t = crate::i18n::use_text();
    if outcome.success {
        rsx! {
            p { id: "{id}-result", role: "status", tabindex: "-1",
                onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
                "{outcome.text}"
            }
        }
    } else if let Some(refusal) = outcome.refusal {
        rsx! { p { id: "{id}-error", role: "alert", "{t.get(Msg::Refused(refusal))}" } }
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
    fn a_refusal_without_coded_details_is_an_unknown_outcome_and_a_coded_one_is_definite() {
        let server = |code: u16, details: Option<&str>| ServerFnError::ServerError {
            message: "anything".into(),
            code,
            details: details.map(|raw| serde_json::from_str(raw).expect("json")),
        };
        // An older server's bare sentence: whether it was recorded is unknown,
        // so the command id is kept.
        assert_eq!(failure(&server(500, None)), Failure::Unknown);
        assert_eq!(
            failure(&ServerFnError::new("Material title is required")),
            Failure::Unknown
        );
        let mut retry = Retry::<Say>::new();
        retry
            .resubmit(1, say("hello"))
            .expect("free")
            .expect("not in flight");
        retry.failed(&failure(&server(500, None)));
        assert!(retry.unknown && retry.request.is_some());
        // A coded payload this build cannot read is a definite generic refusal.
        for raw in [
            r#"{"schema_version":1,"code":"SomethingNew"}"#,
            r#"{"schema_version":2,"code":"NotFound"}"#,
            r#"{"unrelated":true}"#,
        ] {
            assert_eq!(
                failure(&server(500, Some(raw))),
                Failure::Rejected(Rejection::unknown()),
                "{raw}"
            );
        }
        // A 401 from the auth layer is the sign-in refusal.
        assert_eq!(
            failure(&server(401, None)),
            Failure::Rejected(Rejection::of(MessageCodeWire::Unauthenticated))
        );
        // No answer at all stays unknown.
        assert_eq!(
            failure(&ServerFnError::Response("offline".into())),
            Failure::Unknown
        );
    }

    #[test]
    fn without_an_unknown_outcome_resubmit_is_submit() {
        let mut retry = Retry::<Say>::new();
        let first = retry
            .resubmit(1, say("hello"))
            .expect("free")
            .expect("not in flight");
        retry.failed(&Failure::Rejected(Rejection::unknown()));
        // A rejected request is retained for unchanged input and replaced by a
        // new command for changed input.
        let same = retry
            .resubmit(1, say("hello"))
            .expect("free")
            .expect("not in flight");
        assert_eq!(same, first);
        retry.failed(&Failure::Rejected(Rejection::unknown()));
        let other = retry
            .resubmit(1, say("other"))
            .expect("free")
            .expect("not in flight");
        assert_ne!(other.command_id, first.command_id);
    }
}
