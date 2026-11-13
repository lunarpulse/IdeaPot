//! Shared form behaviour (EXPERIENCE.md input and feedback conventions): every
//! problem of a submission at once in field order, the first one taking the
//! focus, how a submission's result is classified and worded, and the state of
//! an on-demand form that closes and points at what it recorded. The retained
//! request and its failure classes are `command.rs`'s (`Retry`, `failure`);
//! the controls are `controls.rs`'s. A surface's form names its fields and
//! rules; nothing here knows a surface.

use dioxus::prelude::*;
use ideapot_kernel::Uuid;

use crate::command::{failure, Failure, CONFLICT};
use crate::controls::{FeedbackMessage, Tone};
use crate::i18n::{use_text, Msg};
use crate::refusal::topic_read_refusal;

/// One problem of a form: the field it belongs to and its sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Issue<F> {
    pub(crate) field: F,
    pub(crate) message: Msg,
}

/// The problems of a form in field order. `F` is the form's field enum whose
/// declaration order is the screen order, so the order of the list never
/// depends on the order the rules ran in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Issues<F>(Vec<Issue<F>>);

impl<F> Default for Issues<F> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<F: Copy + Ord> Issues<F> {
    pub(crate) fn new(mut issues: Vec<Issue<F>>) -> Self {
        issues.sort_by_key(|issue| issue.field);
        Self(issues)
    }

    pub(crate) fn none() -> Self {
        Self(Vec::new())
    }

    /// The first problem on the screen: where the focus goes.
    pub(crate) fn first(&self) -> Option<&Issue<F>> {
        self.0.first()
    }

    pub(crate) fn message_of(&self, field: F) -> Option<&Msg> {
        self.0
            .iter()
            .find(|issue| issue.field == field)
            .map(|issue| &issue.message)
    }

    /// A corrected field has no problem any more.
    pub(crate) fn clear(&mut self, field: F) {
        self.0.retain(|issue| issue.field != field);
    }

    pub(crate) fn retain(&mut self, keep: impl Fn(&Issue<F>) -> bool) {
        self.0.retain(keep);
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// What the status line under a form says about the last submission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FormStatus {
    /// The client's check found this many problems; nothing was sent.
    Invalid(usize),
    /// The server refused it, in its own wording.
    Rejected(String),
    /// The topic or the target changed; an explicit reload discards the draft.
    Conflict(String),
    /// The server may or may not have recorded it.
    Unknown,
    /// The input changed while an earlier submission is unconfirmed.
    UnconfirmedEdited,
    /// The topic can no longer be reached by this member.
    TopicUnavailable,
}

impl FormStatus {
    /// The status line's tone: an edit blocked by an unconfirmed submission is
    /// a warning, every other status an error.
    pub(crate) fn tone(&self) -> Tone {
        match self {
            FormStatus::UnconfirmedEdited => Tone::Warning,
            _ => Tone::Error,
        }
    }

    pub(crate) fn message(&self) -> Msg {
        match self {
            FormStatus::Invalid(count) => Msg::FormInvalid(*count),
            FormStatus::Rejected(text) | FormStatus::Conflict(text) => {
                Msg::FormRejected(text.clone())
            }
            FormStatus::Unknown => Msg::FormUnknown,
            FormStatus::UnconfirmedEdited => Msg::FormUnconfirmedEdited,
            FormStatus::TopicUnavailable => Msg::FormTopicUnavailable,
        }
    }
}

/// How a failed submission is told: a coded refusal of the topic first (the
/// code, never the message text, decides), then `command::failure`.
pub(crate) fn classify(error: &ServerFnError) -> FormStatus {
    if topic_read_refusal(error).is_some() {
        return FormStatus::TopicUnavailable;
    }
    match failure(error) {
        Failure::Unknown => FormStatus::Unknown,
        Failure::Conflict => FormStatus::Conflict(CONFLICT.into()),
        Failure::Rejected(text) => FormStatus::Rejected(text),
    }
}

/// The form's one status line: a polite or assertive feedback-message of the
/// last submission, absent when there is nothing to say.
#[component]
pub(crate) fn FormStatusLine(id: String, status: Option<FormStatus>) -> Element {
    let t = use_text();
    let Some(status) = status else {
        return rsx! {};
    };
    rsx! {
        FeedbackMessage { id, tone: status.tone(), text: t.get(status.message()).into_owned() }
    }
}

/// The state of a form opened on demand beside what it adds to. It closes only
/// when the server has confirmed the record and then asks for the focus to go
/// to that record, once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct OnDemand {
    pub(crate) open: bool,
    /// What the last confirmed submission recorded; the success sentence is
    /// shown while it is `Some`.
    pub(crate) recorded: Option<Uuid>,
    /// The record the focus is still to go to, once the read that holds it is
    /// on the screen.
    pub(crate) focus_pending: Option<Uuid>,
}

impl OnDemand {
    pub(crate) fn opened(&mut self) {
        self.open = true;
        self.recorded = None;
        self.focus_pending = None;
    }

    pub(crate) fn closed(&mut self) {
        self.open = false;
    }

    pub(crate) fn committed(&mut self, id: Uuid) {
        self.open = false;
        self.recorded = Some(id);
        self.focus_pending = Some(id);
    }

    /// A submission settled: only a confirmed record closes the form; any
    /// failure, an unknown outcome included, leaves it as it is.
    pub(crate) fn settled(&mut self, outcome: Result<Uuid, &FormStatus>) {
        if let Ok(id) = outcome {
            self.committed(id);
        }
    }

    pub(crate) fn focus_applied(&mut self) {
        self.focus_pending = None;
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use ideapot_wire::MessageCodeWire;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Field {
        First,
        Second,
        Third,
    }

    fn issue(field: Field) -> Issue<Field> {
        Issue {
            field,
            message: Msg::ClaimBodyRequired,
        }
    }

    #[test]
    fn issues_keep_field_order_whatever_the_insert_order() {
        let issues = Issues::new(vec![
            issue(Field::Third),
            issue(Field::First),
            issue(Field::Second),
        ]);
        // Whatever order they were found in, the first is the first on screen.
        assert_eq!(issues.first().map(|issue| issue.field), Some(Field::First));
        assert_eq!(issues.len(), 3);

        let mut issues = issues;
        issues.clear(Field::First);
        assert_eq!(issues.first().map(|issue| issue.field), Some(Field::Second));
        issues.clear(Field::Second);
        issues.clear(Field::Third);
        assert!(issues.is_empty());
    }

    fn coded(message: &str) -> ServerFnError {
        ServerFnError::ServerError {
            message: message.into(),
            code: 500,
            details: Some(ideapot_wire::refusal_details(
                MessageCodeWire::TopicUnavailable,
            )),
        }
    }

    fn plain(message: &str) -> ServerFnError {
        ServerFnError::ServerError {
            message: message.into(),
            code: 500,
            details: None,
        }
    }

    #[test]
    fn classify_reads_the_refusal_code_before_the_message() {
        // The code decides, whatever the message says.
        for message in ["request denied", "unauthenticated", "anything else"] {
            assert_eq!(
                classify(&coded(message)),
                FormStatus::TopicUnavailable,
                "{message}"
            );
        }
        // No code: the message is never read as a refusal of the topic.
        assert!(matches!(
            classify(&plain("not found")),
            FormStatus::Rejected(_)
        ));
        assert_eq!(
            classify(&plain(CONFLICT)),
            FormStatus::Conflict(CONFLICT.into())
        );
        assert_eq!(
            classify(&plain("Claim body is required")),
            FormStatus::Rejected("Claim body is required".into())
        );
        assert_eq!(
            classify(&plain("Topic workbench unavailable")),
            FormStatus::Unknown
        );
        assert_eq!(
            classify(&ServerFnError::Request(
                dioxus::fullstack::RequestError::Connect("down".into())
            )),
            FormStatus::Unknown
        );
    }

    #[test]
    fn on_demand_closes_and_targets_only_after_commit() {
        let id = Uuid::now_v7();
        let mut form = OnDemand::default();
        form.opened();
        assert!(form.open);

        // No failure closes the form or aims the focus.
        for status in [
            FormStatus::Unknown,
            FormStatus::Invalid(2),
            FormStatus::Rejected("no".into()),
            FormStatus::Conflict(CONFLICT.into()),
            FormStatus::UnconfirmedEdited,
            FormStatus::TopicUnavailable,
        ] {
            form.settled(Err(&status));
            assert!(form.open, "{status:?}");
            assert_eq!(form.recorded, None, "{status:?}");
            assert_eq!(form.focus_pending, None, "{status:?}");
        }

        form.settled(Ok(id));
        assert!(!form.open);
        assert_eq!(form.recorded, Some(id));
        assert_eq!(form.focus_pending, Some(id));

        form.focus_applied();
        assert_eq!(form.focus_pending, None);
        assert_eq!(form.recorded, Some(id), "the sentence outlives the focus");

        form.opened();
        assert!(form.open);
        assert_eq!(form.recorded, None);
    }

    #[test]
    fn a_status_says_its_catalog_sentence_with_its_tone() {
        assert_eq!(FormStatus::Invalid(2).message(), Msg::FormInvalid(2));
        assert_eq!(FormStatus::Unknown.message(), Msg::FormUnknown);
        assert_eq!(
            FormStatus::Conflict(CONFLICT.into()).message(),
            Msg::FormRejected(CONFLICT.into())
        );
        assert_eq!(FormStatus::UnconfirmedEdited.tone(), Tone::Warning);
        assert_eq!(FormStatus::Unknown.tone(), Tone::Error);
    }
}
