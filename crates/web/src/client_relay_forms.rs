// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The forms of the client relay screen (S-11) on the shared form
//! behaviour: a question for the client and a client opinion (the screen's
//! primary actions), on a question its client answer, its relay and its no
//! response, on a client statement its correction and the client's later
//! statement, the result relay (its opening button opens the result
//! preview) and, on a result relay, the client's response. Every problem
//! the input alone decides is shown at once with the server's sentence, the
//! first one takes the focus and nothing is sent. The drafts, problems,
//! status lines, retained requests, open forms, the result preview and the
//! last receipt of each form are the topic frame's ([`ClientRelayForms`]):
//! they outlive a move between the topic's screens, the frame sends the
//! requests and sees an explicit read again, and a coded refusal of the
//! topic clears them all.
//!
//! The first touch (the submit included) pins what a draft is drafted
//! against: the wording a correction compares with ("nothing to correct"),
//! the relay a no response is for, the current response a client response
//! relates to, and each record the client's words are marked as changing,
//! at the version on screen when it was checked; a result relay sends what
//! its preview captured when it opened. A later read never re-bases a draft
//! (only the member's own edits change it; a read that moves the official
//! content invalidates the preview instead), and a draft the server refuses
//! as a conflict is discarded only by an explicit read again. Only sending
//! the same input again confirms an unknown outcome, and a form stays
//! offered while its outcome is unconfirmed, even once the read shows its
//! statement superseded, its question past the relayed stage or no
//! official content. A client response draws its conditions, its relation
//! to the current response, the reason of a correction and its marks only
//! where they apply; a hidden field keeps its value but is neither checked
//! nor sent.
//!
//! One record, one confirmation: while a form of a question (its answer,
//! relay and no response), of a statement (its correction and later
//! statement) or of the result review (the result relay against every
//! client response) is in flight or unconfirmed, the record's other forms
//! say why beside their opening button and do not open. A correction is the
//! recorder's: a member the shell names as someone else sees why and cannot
//! open it (without a shell handle the server judges).
//!
//! The rows' forms are drawn without their landing; the screen waits for
//! each confirmed record itself ([`RelayLandings`]), so a form whose opening
//! button goes away with the read (a superseded statement, a question past
//! the relayed stage) still lands on what it recorded.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::OfficialAgreementStateWire;
use ideapot_wire::client_relay::*;
use ideapot_wire::SignedInWire;

use crate::client_relay::{
    channel_value, correct_client_statement, outcome_attr, pose_client_question,
    record_client_answer, record_client_no_response, record_client_opinion,
    record_client_question_relayed, record_client_review, record_result_review_relay,
    supersede_client_statement, CHANNELS,
};
use crate::client_relay_area::{
    channel_text, ResultPreviewBody, Statement, PREVIEW_BOUNDARY, RESULT_PREVIEW,
};
use crate::command::Command;
use crate::controls::{CheckOption, ChoiceGroup, InputControl, SelectControl};
use crate::form::{
    action_offered, number_key, opener_reason_id, record_anchor, use_form, use_form_store_with,
    use_landing, FormDisclosure, FormDisclosureView, FormRequest, FormShell, FormSpec, FormStatus,
    FormStore, Issue, Issues, Landing, LandingReads, OnDemand,
};
use crate::i18n::{use_text, Msg, Text};
use crate::refusal::Rejection;
use crate::topic_frame::{ClientRelaySnapshot, PanelRead, TopicFrameState};
use crate::workbench::{date_micros, server_field_name};
use ideapot_wire::workbench::MaterialCitationWire;

// ── The server's limits ────────────────────────────────────────────────────

/// The server's limits, in characters (and marks).
pub(crate) const QUESTION_MAX: usize = 1000;
pub(crate) const QUOTE_MAX: usize = 4000;
pub(crate) const SPEAKER_MAX: usize = 120;
pub(crate) const REASON_MAX: usize = 1000;
pub(crate) const MAX_MARKS: usize = 8;
pub(crate) const CONDITIONS_MAX: usize = 2000;

/// The id base of the question form and of the opinion form.
pub(crate) const POSE_BASE: &str = "client-question";
pub(crate) const OPINION_BASE: &str = "client-opinion";
/// The id base of the result relay form (its opening button opens the
/// preview).
pub(crate) const RESULT_BASE: &str = "client-result-relay";
/// Its opening button (`FormToggle`'s `{base}-toggle`).
const RESULT_TOGGLE: &str = "client-result-relay-toggle";

pub(crate) fn answer_base(question: u64) -> String {
    format!("client-answer-{question}")
}

pub(crate) fn relay_base(question: u64) -> String {
    format!("client-question-{question}-relay")
}

pub(crate) fn no_response_base(question: u64) -> String {
    format!("client-question-{question}-no-response")
}

pub(crate) fn correct_base(statement: u64) -> String {
    format!("client-statement-{statement}-correct")
}

pub(crate) fn later_base(statement: u64) -> String {
    format!("client-statement-{statement}-later")
}

pub(crate) fn review_base(result_relay: u64) -> String {
    format!("client-result-relay-{result_relay}-review")
}

// ── Pure reading of the input ──────────────────────────────────────────────

/// The channel a select value names (the wire's snake_case token).
pub(crate) fn channel_of(value: &str) -> Option<ClientChannelWire> {
    CHANNELS
        .into_iter()
        .find(|channel| channel_value(channel) == value)
}

/// Midnight UTC of an exact `YYYY-MM-DD` calendar date.
pub(crate) fn said_on(value: &str) -> Option<i64> {
    let value = value.trim();
    if value.len() != 10
        || value
            .as_bytes()
            .iter()
            .enumerate()
            .any(|(index, byte)| match index {
                4 | 7 => *byte != b'-',
                _ => !byte.is_ascii_digit(),
            })
    {
        return None;
    }
    date_micros(value).filter(|micros| date_value(*micros) == value)
}

/// The `YYYY-MM-DD` text of a day, as a date field shows it.
pub(crate) fn date_value(micros: i64) -> String {
    let stamp = crate::workbench::utc_value(micros);
    stamp.split(' ').next().unwrap_or_default().to_owned()
}

/// The channel choices, by their wire value and their label.
pub(crate) fn channel_options(t: Text) -> Vec<(String, String)> {
    CHANNELS
        .iter()
        .map(|channel| {
            (
                channel_value(channel).to_owned(),
                t.get(channel_text(channel)).into_owned(),
            )
        })
        .collect()
}

/// One record a recorder can mark: its place among the candidates, its
/// accessible name and the mark it sends at the version on screen.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Candidate {
    pub(crate) place: usize,
    pub(crate) label: Msg,
    pub(crate) mark: ClientContextMarkWire,
}

/// Claims in recording order, then invariants, then the decision, as read.
pub(crate) fn candidates(targets: &ClientContextCandidatesWire) -> Vec<Candidate> {
    let claims = targets.claims.iter().map(|claim| {
        (
            Msg::MarkClaimOption {
                text: claim.text.clone(),
                state: claim.state.clone(),
            },
            ClientContextMarkWire::Claim {
                claim_id: claim.claim_id,
                version: claim.version,
            },
        )
    });
    let invariants = targets.invariants.iter().map(|invariant| {
        (
            Msg::MarkInvariantOption {
                text: invariant.text.clone(),
                version: invariant.version,
            },
            ClientContextMarkWire::Invariant {
                invariant_id: invariant.invariant_id,
                version: invariant.version,
            },
        )
    });
    let decision = targets.decision.iter().map(|decision| {
        (
            Msg::MarkDecisionOption {
                version: decision.wording_version,
                text: decision.text.clone(),
            },
            ClientContextMarkWire::Decision {
                wording_version: decision.wording_version,
            },
        )
    });
    claims
        .chain(invariants)
        .chain(decision)
        .enumerate()
        .map(|(place, (label, mark))| Candidate { place, label, mark })
        .collect()
}

/// Whether two marks name the same record, whatever its version.
pub(crate) fn same_record(a: &ClientContextMarkWire, b: &ClientContextMarkWire) -> bool {
    match (a, b) {
        (
            ClientContextMarkWire::Claim { claim_id: a, .. },
            ClientContextMarkWire::Claim { claim_id: b, .. },
        ) => a == b,
        (
            ClientContextMarkWire::Invariant {
                invariant_id: a, ..
            },
            ClientContextMarkWire::Invariant {
                invariant_id: b, ..
            },
        ) => a == b,
        (ClientContextMarkWire::Decision { .. }, ClientContextMarkWire::Decision { .. }) => true,
        _ => false,
    }
}

/// The problem of one text, in the server's order: a control character in
/// what was typed (before trimming), then an empty and a too long trimmed
/// text. `wording` is the empty, control and too long sentence.
fn text_issue(raw: &str, max_chars: usize, block: bool, wording: [Msg; 3]) -> Option<Msg> {
    let [empty, control, long] = wording;
    if ideapot_wire::client_text_has_controls(raw, block) {
        return Some(control);
    }
    let text = raw.trim();
    if text.is_empty() {
        Some(empty)
    } else if text.chars().count() > max_chars {
        Some(long)
    } else {
        None
    }
}

fn question_wording() -> [Msg; 3] {
    [
        Msg::ClientQuestionEmpty,
        Msg::ClientQuestionControl,
        Msg::ClientQuestionTooLong,
    ]
}

fn quote_wording() -> [Msg; 3] {
    [Msg::QuoteEmpty, Msg::QuoteControl, Msg::QuoteTooLong]
}

fn speaker_wording() -> [Msg; 3] {
    [Msg::SpeakerEmpty, Msg::SpeakerControl, Msg::SpeakerTooLong]
}

fn correction_reason_wording() -> [Msg; 3] {
    [
        Msg::CorrectionReasonEmpty,
        Msg::RelayReasonControl,
        Msg::RelayReasonTooLong,
    ]
}

fn no_response_reason_wording() -> [Msg; 3] {
    [
        Msg::NoResponseReasonEmpty,
        Msg::RelayReasonControl,
        Msg::RelayReasonTooLong,
    ]
}

fn conditions_wording() -> [Msg; 3] {
    [
        Msg::ClientConditionsEmpty,
        Msg::ClientConditionsControl,
        Msg::ClientConditionsTooLong,
    ]
}

fn review_reason_wording() -> [Msg; 3] {
    [
        Msg::ReviewReasonEmpty,
        Msg::RelayReasonControl,
        Msg::RelayReasonTooLong,
    ]
}

// ── The fields and edits ───────────────────────────────────────────────────

/// Every field of the nine forms, in the order the forms draw them: a
/// form's problems are listed (and the first focused) in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RelayField {
    Question,
    Outcome,
    Conditions,
    Quote,
    Speaker,
    Channel,
    SaidOn,
    RelayedOn,
    CheckedOn,
    Changes,
    Reason,
    NoResponseReason,
    Evidence,
    Relation,
    ReviewReason,
    ReviewChanges,
}

impl RelayField {
    /// The field's name in `workbench::field_key`.
    pub(crate) fn name(self) -> &'static str {
        match self {
            RelayField::Question => crate::machine_text::CLIENT_RELAY_QUESTION_FIELD,
            RelayField::Outcome => crate::machine_text::CLIENT_RELAY_OUTCOME_FIELD,
            RelayField::Conditions => crate::machine_text::CLIENT_RELAY_CONDITIONS_FIELD,
            RelayField::Quote => crate::machine_text::CLIENT_RELAY_QUOTE_FIELD,
            RelayField::Speaker => crate::machine_text::CLIENT_RELAY_SPEAKER_FIELD,
            RelayField::Channel => crate::machine_text::CLIENT_RELAY_CHANNEL_FIELD,
            RelayField::SaidOn => crate::machine_text::CLIENT_RELAY_SAID_ON_FIELD,
            RelayField::RelayedOn => crate::machine_text::CLIENT_RELAY_RELAYED_ON_FIELD,
            RelayField::CheckedOn => crate::machine_text::CLIENT_RELAY_CHECKED_ON_FIELD,
            RelayField::Changes => crate::machine_text::CLIENT_RELAY_CHANGES_FIELD,
            RelayField::Reason => crate::machine_text::CLIENT_RELAY_CORRECTION_REASON_FIELD,
            RelayField::NoResponseReason => {
                crate::machine_text::CLIENT_RELAY_NO_RESPONSE_REASON_FIELD
            }
            RelayField::Evidence => crate::machine_text::CLIENT_RELAY_EVIDENCE_FIELD,
            RelayField::Relation => crate::machine_text::CLIENT_RELAY_RELATION_FIELD,
            RelayField::ReviewReason => crate::machine_text::CLIENT_RELAY_REVIEW_REASON_FIELD,
            RelayField::ReviewChanges => crate::machine_text::CLIENT_RELAY_REVIEW_CHANGES_FIELD,
        }
    }

    /// The id of the field's control (the group's, for the marks).
    pub(crate) fn id(self, base: &str) -> String {
        let slug = match self {
            RelayField::Question => "question",
            RelayField::Outcome => "response",
            RelayField::Conditions => "conditions",
            RelayField::Quote => "quote",
            RelayField::Speaker => "speaker",
            RelayField::Channel => "channel",
            RelayField::SaidOn => "said-on",
            RelayField::RelayedOn => "relayed-on",
            RelayField::CheckedOn => "checked-on",
            RelayField::Changes | RelayField::ReviewChanges => "changes",
            RelayField::Reason | RelayField::NoResponseReason | RelayField::ReviewReason => {
                "reason"
            }
            RelayField::Evidence => "evidence",
            RelayField::Relation => "relation",
        };
        format!("{base}-{slug}")
    }
}

/// The field among `drawn` a server refusal is tied to. The refusals of the
/// marks name one input; the review form draws it as its own group.
fn server_field_among(refusal: Rejection, drawn: &[RelayField]) -> Option<RelayField> {
    let name = server_field_name(refusal, |_| true)?;
    drawn
        .iter()
        .copied()
        .find(|field| field.name() == name)
        .or_else(|| {
            (name == crate::machine_text::CLIENT_RELAY_CHANGES_FIELD)
                .then(|| {
                    drawn
                        .iter()
                        .copied()
                        .find(|field| *field == RelayField::ReviewChanges)
                })
                .flatten()
        })
}

/// An edit of a form of this screen: a text or choice typed into a field,
/// a record checked or unchecked among the candidates (at its place and at
/// the version on screen), or an evidence material chosen (its pseudonymous
/// value and the material it names among those on screen).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RelayEdit {
    Text(RelayField, String),
    Mark {
        place: usize,
        mark: ClientContextMarkWire,
        checked: bool,
    },
    Evidence {
        value: String,
        citation: Option<MaterialCitationWire>,
    },
}

/// The marks of a draft, kept in candidate order at the version each was
/// checked at: a later read moves no version, and only the member's own
/// check or uncheck changes them.
fn apply_mark(
    marks: &mut Vec<(usize, ClientContextMarkWire)>,
    place: usize,
    mark: ClientContextMarkWire,
    checked: bool,
) {
    marks.retain(|(_, kept)| !same_record(kept, &mark));
    if checked {
        marks.push((place, mark));
        marks.sort_by_key(|(place, _)| *place);
    }
}

/// Moves each mark of a fresh submit to the version `candidates` shows (a
/// record no longer listed keeps the version it was checked at; the server
/// judges it).
fn marks_at_versions(marks: &mut [(usize, ClientContextMarkWire)], candidates: &[Candidate]) {
    for (_, mark) in marks {
        if let Some(listed) = candidates
            .iter()
            .find(|candidate| same_record(&candidate.mark, mark))
        {
            *mark = listed.mark;
        }
    }
}

/// A request that carries marks: the versions it was sent with.
pub(crate) trait MarkedRequest {
    fn sent_marks(&self) -> &[ClientContextMarkWire];
}

macro_rules! marked_request {
    ($($wire:ty),*) => {$(
        impl MarkedRequest for $wire {
            fn sent_marks(&self) -> &[ClientContextMarkWire] {
                &self.changes
            }
        }
    )*};
}

marked_request!(
    RecordClientAnswerWire,
    RecordClientOpinionWire,
    SupersedeClientStatementWire,
    RecordClientReviewWire
);

/// While a request is unconfirmed, each mark of the draft whose record the
/// retained request also marks goes back to the version it was sent at: a
/// read moved no version the member chose, and re-checking a record the
/// member unchecked restores the retained selection (reverting an edit is
/// no divergence). Once the draft marks exactly the records the retained
/// request marks, they go back to the order it sent them in too: a read
/// that listed a new record before them moved their places, so a record
/// checked again may sort after one it was sent before. A record the
/// retained request does not mark, or one the draft no longer marks, still
/// differs.
fn marks_as_retained(
    marks: &mut [(usize, ClientContextMarkWire)],
    retained: &[ClientContextMarkWire],
) {
    for (_, mark) in marks.iter_mut() {
        if let Some(sent) = retained.iter().find(|sent| same_record(sent, mark)) {
            *mark = *sent;
        }
    }
    let marked =
        |mark: &ClientContextMarkWire| marks.iter().any(|(_, kept)| same_record(kept, mark));
    let same_selection = marks.len() == retained.len() && retained.iter().all(marked);
    if same_selection {
        marks.sort_by_key(|(_, mark)| {
            retained
                .iter()
                .position(|sent| same_record(sent, mark))
                .unwrap_or(usize::MAX)
        });
    }
}

// ── A question ─────────────────────────────────────────────────────────────

/// A question as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct QuestionDraft {
    pub(crate) question: String,
}

/// A question the team keeps for the client.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PoseSpec;

impl FormSpec for PoseSpec {
    type Draft = QuestionDraft;
    type Field = RelayField;
    type Edit = RelayEdit;
    type Ctx = ();
    type Request = PoseClientQuestionWire;
    const FOLLOWS_READ: bool = false;

    fn initial(_: &()) -> QuestionDraft {
        QuestionDraft::default()
    }

    fn apply(draft: &mut QuestionDraft, edit: RelayEdit) -> RelayField {
        if let RelayEdit::Text(_, value) = edit {
            draft.question = value;
        }
        RelayField::Question
    }

    fn validate(draft: &QuestionDraft) -> Issues<RelayField> {
        let issues =
            text_issue(&draft.question, QUESTION_MAX, true, question_wording()).map(|message| {
                Issue {
                    field: RelayField::Question,
                    message,
                }
            });
        Issues::new(issues.into_iter().collect())
    }

    fn revalidates(_: RelayField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &QuestionDraft) -> PoseClientQuestionWire {
        PoseClientQuestionWire {
            command_id: Uuid::nil(),
            topic_id,
            question: draft.question.trim().to_owned(),
        }
    }

    fn field_id(field: RelayField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<RelayField> {
        server_field_among(refusal, &[RelayField::Question])
    }

    fn forgets_refused() -> bool {
        true
    }
}

// ── A client statement: an answer, an opinion, a later statement ───────────

/// A client statement as typed: the record it is for (the question an
/// answer answers, the statement a later statement supersedes), the
/// client's words, who said it, the channel, the day and the marks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StatementDraft {
    pub(crate) target: u64,
    pub(crate) quote: String,
    pub(crate) speaker: String,
    pub(crate) channel: String,
    pub(crate) said_on: String,
    pub(crate) marks: Vec<(usize, ClientContextMarkWire)>,
}

impl StatementDraft {
    fn apply(&mut self, edit: RelayEdit) -> RelayField {
        match edit {
            RelayEdit::Text(field, value) => {
                match field {
                    RelayField::Quote => self.quote = value,
                    RelayField::Speaker => self.speaker = value,
                    RelayField::Channel => self.channel = value,
                    RelayField::SaidOn => self.said_on = value,
                    _ => {}
                }
                field
            }
            RelayEdit::Mark {
                place,
                mark,
                checked,
            } => {
                apply_mark(&mut self.marks, place, mark, checked);
                RelayField::Changes
            }
            RelayEdit::Evidence { .. } => RelayField::Evidence,
        }
    }

    /// The marks it sends, in candidate order.
    pub(crate) fn changes(&self) -> Vec<ClientContextMarkWire> {
        self.marks.iter().map(|(_, mark)| *mark).collect()
    }

    /// The marks at the versions `candidates` shows: what a fresh submit
    /// sends (a record no longer listed keeps the version it was checked
    /// at; the server judges it).
    pub(crate) fn at_versions_on_screen(&mut self, candidates: &[Candidate]) {
        marks_at_versions(&mut self.marks, candidates);
    }
}

/// Before a submit of a client statement: a fresh submit sends each mark
/// at the version on screen; while a request is in flight or unconfirmed
/// the draft is left as it was sent, so a read that moved a version is no
/// edit of the member's and the same submit sends the retained request.
pub(crate) fn prepare_statement_submit<S>(
    model: &mut crate::form::FormModel<S>,
    candidates: &[Candidate],
) where
    S: FormSpec<Draft = StatementDraft>,
    S::Request: MarkedRequest,
{
    if !model.unsettled() {
        model.draft.at_versions_on_screen(candidates);
    } else if let Some(request) = &model.retry.request {
        marks_as_retained(&mut model.draft.marks, request.sent_marks());
    }
}

/// Submits a client statement form (see [`prepare_statement_submit`]).
fn submit_statement<S>(form: &crate::form::FormHandle<S>, ctx: &S::Ctx, candidates: &[Candidate])
where
    S: FormSpec<Draft = StatementDraft>,
    S::Request: MarkedRequest,
{
    let mut model = form.slot.model;
    prepare_statement_submit(&mut model.write(), candidates);
    form.submit(ctx);
}

/// The problems of the client's words, who said it, the channel and the
/// day, in field order.
fn wording_issues(
    quote: &str,
    speaker: &str,
    channel: &str,
    said: &str,
    found: &mut Vec<Issue<RelayField>>,
) {
    let mut add = |field, problem: Option<Msg>| {
        if let Some(message) = problem {
            found.push(Issue { field, message });
        }
    };
    add(
        RelayField::Quote,
        text_issue(quote, QUOTE_MAX, true, quote_wording()),
    );
    add(
        RelayField::Speaker,
        text_issue(speaker, SPEAKER_MAX, false, speaker_wording()),
    );
    add(
        RelayField::Channel,
        channel_of(channel).is_none().then_some(Msg::ChooseChannel),
    );
    add(
        RelayField::SaidOn,
        said_on(said).is_none().then_some(Msg::SaidOnFormat),
    );
}

fn statement_issues(draft: &StatementDraft) -> Issues<RelayField> {
    let mut found = Vec::new();
    wording_issues(
        &draft.quote,
        &draft.speaker,
        &draft.channel,
        &draft.said_on,
        &mut found,
    );
    if draft.marks.len() > MAX_MARKS {
        found.push(Issue {
            field: RelayField::Changes,
            message: Msg::TooManyMarks,
        });
    }
    Issues::new(found)
}

/// The fields a client statement draws.
const STATEMENT_FIELDS: [RelayField; 5] = [
    RelayField::Quote,
    RelayField::Speaker,
    RelayField::Channel,
    RelayField::SaidOn,
    RelayField::Changes,
];

/// The checked input of a statement: its words and source, trimmed as the
/// server reads them.
struct Said {
    quote: String,
    speaker: String,
    channel: ClientChannelWire,
    source_time_micros: i64,
}

fn said_of(quote: &str, speaker: &str, channel: &str, said: &str) -> Said {
    Said {
        quote: quote.trim().to_owned(),
        speaker: speaker.trim().to_owned(),
        // A valid draft has both; a draft that failed the rules is never
        // turned into a request.
        channel: channel_of(channel).unwrap_or(ClientChannelWire::Other),
        source_time_micros: said_on(said).unwrap_or_default(),
    }
}

/// The client's answer to question `target`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AnswerSpec;

impl FormSpec for AnswerSpec {
    type Draft = StatementDraft;
    type Field = RelayField;
    type Edit = RelayEdit;
    /// The question answered.
    type Ctx = u64;
    type Request = RecordClientAnswerWire;
    const FOLLOWS_READ: bool = false;

    fn initial(question: &u64) -> StatementDraft {
        StatementDraft {
            target: *question,
            ..StatementDraft::default()
        }
    }

    fn apply(draft: &mut StatementDraft, edit: RelayEdit) -> RelayField {
        draft.apply(edit)
    }

    fn validate(draft: &StatementDraft) -> Issues<RelayField> {
        statement_issues(draft)
    }

    fn revalidates(_: RelayField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &StatementDraft) -> RecordClientAnswerWire {
        let said = said_of(&draft.quote, &draft.speaker, &draft.channel, &draft.said_on);
        RecordClientAnswerWire {
            command_id: Uuid::nil(),
            topic_id,
            question: draft.target,
            quote: said.quote,
            speaker: said.speaker,
            channel: said.channel,
            source_time_micros: said.source_time_micros,
            changes: draft.changes(),
        }
    }

    fn field_id(field: RelayField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<RelayField> {
        server_field_among(refusal, &STATEMENT_FIELDS)
    }

    fn forgets_refused() -> bool {
        true
    }

    /// The question is the form's own (its key): every touch names it.
    fn refresh_pin(draft: &mut StatementDraft, question: &u64) {
        draft.target = *question;
    }
}

/// A client opinion: what the client said on their own.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OpinionSpec;

impl FormSpec for OpinionSpec {
    type Draft = StatementDraft;
    type Field = RelayField;
    type Edit = RelayEdit;
    type Ctx = ();
    type Request = RecordClientOpinionWire;
    const FOLLOWS_READ: bool = false;

    fn initial(_: &()) -> StatementDraft {
        StatementDraft::default()
    }

    fn apply(draft: &mut StatementDraft, edit: RelayEdit) -> RelayField {
        draft.apply(edit)
    }

    fn validate(draft: &StatementDraft) -> Issues<RelayField> {
        statement_issues(draft)
    }

    fn revalidates(_: RelayField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &StatementDraft) -> RecordClientOpinionWire {
        let said = said_of(&draft.quote, &draft.speaker, &draft.channel, &draft.said_on);
        RecordClientOpinionWire {
            command_id: Uuid::nil(),
            topic_id,
            quote: said.quote,
            speaker: said.speaker,
            channel: said.channel,
            source_time_micros: said.source_time_micros,
            changes: draft.changes(),
        }
    }

    fn field_id(field: RelayField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<RelayField> {
        server_field_among(refusal, &STATEMENT_FIELDS)
    }

    fn forgets_refused() -> bool {
        true
    }
}

/// What the client said later instead of statement `target`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LaterSpec;

impl FormSpec for LaterSpec {
    type Draft = StatementDraft;
    type Field = RelayField;
    type Edit = RelayEdit;
    /// The statement superseded.
    type Ctx = u64;
    type Request = SupersedeClientStatementWire;
    const FOLLOWS_READ: bool = false;

    fn initial(statement: &u64) -> StatementDraft {
        StatementDraft {
            target: *statement,
            ..StatementDraft::default()
        }
    }

    fn apply(draft: &mut StatementDraft, edit: RelayEdit) -> RelayField {
        draft.apply(edit)
    }

    fn validate(draft: &StatementDraft) -> Issues<RelayField> {
        statement_issues(draft)
    }

    fn revalidates(_: RelayField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &StatementDraft) -> SupersedeClientStatementWire {
        let said = said_of(&draft.quote, &draft.speaker, &draft.channel, &draft.said_on);
        SupersedeClientStatementWire {
            command_id: Uuid::nil(),
            topic_id,
            supersedes: draft.target,
            quote: said.quote,
            speaker: said.speaker,
            channel: said.channel,
            source_time_micros: said.source_time_micros,
            changes: draft.changes(),
        }
    }

    fn field_id(field: RelayField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<RelayField> {
        server_field_among(refusal, &STATEMENT_FIELDS)
    }

    fn forgets_refused() -> bool {
        true
    }

    fn refresh_pin(draft: &mut StatementDraft, statement: &u64) {
        draft.target = *statement;
    }
}

// ── A correction ───────────────────────────────────────────────────────────

/// What a correction reads: the statement and its current wording.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CorrectCtx {
    pub(crate) statement: u64,
    pub(crate) wording: ClientWordingWire,
}

impl CorrectCtx {
    pub(crate) fn of(said: &Statement) -> Self {
        Self {
            statement: said.statement,
            wording: said.wording(),
        }
    }
}

/// A correction as typed: the wording it started from (what "nothing to
/// correct" compares with and the version it corrects), the whole new
/// wording and why.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CorrectDraft {
    pub(crate) statement: u64,
    pub(crate) baseline: Option<ClientWordingWire>,
    pub(crate) quote: String,
    pub(crate) speaker: String,
    pub(crate) channel: String,
    pub(crate) said_on: String,
    pub(crate) reason: String,
}

/// The correction of a transcription error in a statement's wording, by
/// the member who recorded it. An untouched draft is the current wording;
/// the first touch pins it as the baseline.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CorrectSpec;

/// The fields a correction draws.
const CORRECT_FIELDS: [RelayField; 5] = [
    RelayField::Quote,
    RelayField::Speaker,
    RelayField::Channel,
    RelayField::SaidOn,
    RelayField::Reason,
];

impl FormSpec for CorrectSpec {
    type Draft = CorrectDraft;
    type Field = RelayField;
    type Edit = RelayEdit;
    type Ctx = CorrectCtx;
    type Request = CorrectClientStatementWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &CorrectCtx) -> CorrectDraft {
        let wording = &ctx.wording;
        CorrectDraft {
            statement: ctx.statement,
            baseline: Some(wording.clone()),
            quote: wording.quote.clone(),
            speaker: wording.speaker.clone(),
            channel: channel_value(&wording.channel).to_owned(),
            said_on: date_value(wording.source_time_micros),
            reason: String::new(),
        }
    }

    fn apply(draft: &mut CorrectDraft, edit: RelayEdit) -> RelayField {
        let RelayEdit::Text(field, value) = edit else {
            return RelayField::Quote;
        };
        match field {
            RelayField::Quote => draft.quote = value,
            RelayField::Speaker => draft.speaker = value,
            RelayField::Channel => draft.channel = value,
            RelayField::SaidOn => draft.said_on = value,
            RelayField::Reason => draft.reason = value,
            _ => {}
        }
        field
    }

    /// Every problem of the new wording and the reason; a wording that is
    /// the one the draft started from is nothing to correct.
    fn validate(draft: &CorrectDraft) -> Issues<RelayField> {
        let mut found = Vec::new();
        wording_issues(
            &draft.quote,
            &draft.speaker,
            &draft.channel,
            &draft.said_on,
            &mut found,
        );
        if found.is_empty() {
            let said = said_of(&draft.quote, &draft.speaker, &draft.channel, &draft.said_on);
            if draft.baseline.as_ref().is_some_and(|baseline| {
                said.quote == baseline.quote
                    && said.speaker == baseline.speaker
                    && said.channel == baseline.channel
                    && said.source_time_micros == baseline.source_time_micros
            }) {
                found.push(Issue {
                    field: RelayField::Quote,
                    message: Msg::NothingToCorrect,
                });
            }
        }
        if let Some(message) =
            text_issue(&draft.reason, REASON_MAX, true, correction_reason_wording())
        {
            found.push(Issue {
                field: RelayField::Reason,
                message,
            });
        }
        Issues::new(found)
    }

    fn revalidates(_: RelayField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &CorrectDraft) -> CorrectClientStatementWire {
        let said = said_of(&draft.quote, &draft.speaker, &draft.channel, &draft.said_on);
        CorrectClientStatementWire {
            command_id: Uuid::nil(),
            topic_id,
            statement: draft.statement,
            version: draft
                .baseline
                .as_ref()
                .map_or(0, |baseline| baseline.version),
            quote: said.quote,
            speaker: said.speaker,
            channel: said.channel,
            source_time_micros: said.source_time_micros,
            reason: draft.reason.trim().to_owned(),
        }
    }

    fn field_id(field: RelayField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<RelayField> {
        server_field_among(refusal, &CORRECT_FIELDS)
    }

    fn forgets_refused() -> bool {
        true
    }
}

// ── A relay and a no response ──────────────────────────────────────────────

/// A relay as typed: the question, how and on which day.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RelayDraft {
    pub(crate) question: u64,
    pub(crate) channel: String,
    pub(crate) relayed_on: String,
}

/// That a topic member passed question `question` on to the client.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RelaySpec;

impl FormSpec for RelaySpec {
    type Draft = RelayDraft;
    type Field = RelayField;
    type Edit = RelayEdit;
    type Ctx = u64;
    type Request = RecordClientQuestionRelayedWire;
    const FOLLOWS_READ: bool = false;

    fn initial(question: &u64) -> RelayDraft {
        RelayDraft {
            question: *question,
            ..RelayDraft::default()
        }
    }

    fn apply(draft: &mut RelayDraft, edit: RelayEdit) -> RelayField {
        let RelayEdit::Text(field, value) = edit else {
            return RelayField::Channel;
        };
        match field {
            RelayField::Channel => draft.channel = value,
            RelayField::RelayedOn => draft.relayed_on = value,
            _ => {}
        }
        field
    }

    fn validate(draft: &RelayDraft) -> Issues<RelayField> {
        let mut found = Vec::new();
        if channel_of(&draft.channel).is_none() {
            found.push(Issue {
                field: RelayField::Channel,
                message: Msg::ChooseChannel,
            });
        }
        if said_on(&draft.relayed_on).is_none() {
            found.push(Issue {
                field: RelayField::RelayedOn,
                message: Msg::RelayDateFormat,
            });
        }
        Issues::new(found)
    }

    fn revalidates(_: RelayField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &RelayDraft) -> RecordClientQuestionRelayedWire {
        RecordClientQuestionRelayedWire {
            command_id: Uuid::nil(),
            topic_id,
            question: draft.question,
            channel: channel_of(&draft.channel).unwrap_or(ClientChannelWire::Other),
            relayed_on_micros: said_on(&draft.relayed_on).unwrap_or_default(),
        }
    }

    fn field_id(field: RelayField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<RelayField> {
        server_field_among(refusal, &[RelayField::Channel, RelayField::RelayedOn])
    }

    fn forgets_refused() -> bool {
        true
    }

    fn refresh_pin(draft: &mut RelayDraft, question: &u64) {
        draft.question = *question;
    }
}

/// What a no response reads: its question and that question's latest relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NoResponseCtx {
    pub(crate) question: u64,
    pub(crate) latest_relay: u64,
}

impl NoResponseCtx {
    pub(crate) fn of(question: &ClientQuestionWire) -> Self {
        Self {
            question: question.question,
            latest_relay: question.relays.last().map_or(0, |relayed| relayed.relay),
        }
    }
}

/// A no response as typed: the question, the relay its first touch pinned
/// (zero until then), the day checked and why.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NoResponseDraft {
    pub(crate) question: u64,
    pub(crate) relay: u64,
    pub(crate) checked_on: String,
    pub(crate) reason: String,
}

impl NoResponseDraft {
    /// The relay the draft is for: the pinned one, else the latest on screen.
    pub(crate) fn relay_or(&self, ctx: &NoResponseCtx) -> u64 {
        if self.relay == 0 {
            ctx.latest_relay
        } else {
            self.relay
        }
    }
}

/// That the client did not respond to the relay of a question the draft was
/// started for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NoResponseSpec;

impl FormSpec for NoResponseSpec {
    type Draft = NoResponseDraft;
    type Field = RelayField;
    type Edit = RelayEdit;
    type Ctx = NoResponseCtx;
    type Request = RecordClientNoResponseWire;
    const FOLLOWS_READ: bool = false;

    fn initial(ctx: &NoResponseCtx) -> NoResponseDraft {
        NoResponseDraft {
            question: ctx.question,
            relay: ctx.latest_relay,
            ..NoResponseDraft::default()
        }
    }

    fn apply(draft: &mut NoResponseDraft, edit: RelayEdit) -> RelayField {
        let RelayEdit::Text(field, value) = edit else {
            return RelayField::CheckedOn;
        };
        match field {
            RelayField::CheckedOn => draft.checked_on = value,
            RelayField::NoResponseReason => draft.reason = value,
            _ => {}
        }
        field
    }

    fn validate(draft: &NoResponseDraft) -> Issues<RelayField> {
        let mut found = Vec::new();
        if said_on(&draft.checked_on).is_none() {
            found.push(Issue {
                field: RelayField::CheckedOn,
                message: Msg::CheckDateFormat,
            });
        }
        if let Some(message) = text_issue(
            &draft.reason,
            REASON_MAX,
            true,
            no_response_reason_wording(),
        ) {
            found.push(Issue {
                field: RelayField::NoResponseReason,
                message,
            });
        }
        Issues::new(found)
    }

    fn revalidates(_: RelayField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &NoResponseDraft) -> RecordClientNoResponseWire {
        RecordClientNoResponseWire {
            command_id: Uuid::nil(),
            topic_id,
            question: draft.question,
            relay: draft.relay,
            checked_on_micros: said_on(&draft.checked_on).unwrap_or_default(),
            reason: draft.reason.trim().to_owned(),
        }
    }

    fn field_id(field: RelayField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<RelayField> {
        server_field_among(
            refusal,
            &[RelayField::CheckedOn, RelayField::NoResponseReason],
        )
    }

    fn forgets_refused() -> bool {
        true
    }

    /// The first touch pins the latest relay on screen; a later relay a
    /// live update or a read again shows never retargets the draft.
    fn refresh_pin(draft: &mut NoResponseDraft, ctx: &NoResponseCtx) {
        draft.question = ctx.question;
        if draft.relay == 0 {
            draft.relay = ctx.latest_relay;
        }
    }
}

// ── A result relay ─────────────────────────────────────────────────────────

const DAY_MICROS: i64 = 86_400_000_000;

/// Midnight UTC of the day of an instant.
fn day_of(micros: i64) -> i64 {
    micros.saturating_sub(micros.rem_euclid(DAY_MICROS))
}

/// What the read shows of the official content a result relay is about:
/// the key a preview captures and when it was officialized (the relay day
/// may not be earlier than that day).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResultCtx {
    pub(crate) key: PreviewKey,
    pub(crate) officialized_at_micros: i64,
}

impl ResultCtx {
    pub(crate) fn of(official: &ClientRelayOfficialWire) -> Self {
        Self {
            key: PreviewKey::of(official),
            officialized_at_micros: official.officialized_at_micros,
        }
    }
}

/// A result relay as typed: what the preview captured when it opened (the
/// request carries exactly that, whatever a later read shows), the channel
/// and the day it was relayed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ResultRelayDraft {
    pub(crate) captured: Option<ResultCtx>,
    pub(crate) channel: String,
    pub(crate) relayed_on: String,
}

/// That a member relayed the official content the preview showed to the
/// client. The preview captures the official version and where it stood
/// when it opens ([`open_preview`]); no read moves that.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResultRelaySpec;

impl FormSpec for ResultRelaySpec {
    type Draft = ResultRelayDraft;
    type Field = RelayField;
    type Edit = RelayEdit;
    /// The official content the read shows now (none once it is gone).
    type Ctx = Option<ResultCtx>;
    type Request = RecordResultReviewRelayWire;
    const FOLLOWS_READ: bool = false;

    fn initial(_: &Option<ResultCtx>) -> ResultRelayDraft {
        ResultRelayDraft::default()
    }

    fn apply(draft: &mut ResultRelayDraft, edit: RelayEdit) -> RelayField {
        let RelayEdit::Text(field, value) = edit else {
            return RelayField::Channel;
        };
        match field {
            RelayField::Channel => draft.channel = value,
            RelayField::RelayedOn => draft.relayed_on = value,
            _ => {}
        }
        field
    }

    /// The channel, and a day that is not before the day the captured
    /// official version was officialized.
    fn validate(draft: &ResultRelayDraft) -> Issues<RelayField> {
        let mut found = Vec::new();
        if channel_of(&draft.channel).is_none() {
            found.push(Issue {
                field: RelayField::Channel,
                message: Msg::ChooseChannel,
            });
        }
        let officialized_on = draft
            .captured
            .map(|captured| day_of(captured.officialized_at_micros));
        let problem = match said_on(&draft.relayed_on) {
            None => Some(Msg::ResultDateFormat),
            Some(day) if officialized_on.is_some_and(|officialized| day < officialized) => {
                Some(Msg::RelayedBeforeOfficialization)
            }
            Some(_) => None,
        };
        if let Some(message) = problem {
            found.push(Issue {
                field: RelayField::RelayedOn,
                message,
            });
        }
        Issues::new(found)
    }

    fn revalidates(_: RelayField) -> bool {
        false
    }

    /// The official version and standing the preview captured, never a
    /// later read's.
    fn request(topic_id: Uuid, draft: &ResultRelayDraft) -> RecordResultReviewRelayWire {
        let key = draft.captured.map(|captured| captured.key);
        RecordResultReviewRelayWire {
            command_id: Uuid::nil(),
            topic_id,
            official_version: key.map_or(0, |key| key.official_version),
            agreement: key.and_then(|key| key.agreement),
            channel: channel_of(&draft.channel).unwrap_or(ClientChannelWire::Other),
            relayed_on_micros: said_on(&draft.relayed_on).unwrap_or_default(),
        }
    }

    fn field_id(field: RelayField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<RelayField> {
        server_field_among(refusal, &[RelayField::Channel, RelayField::RelayedOn])
    }

    fn forgets_refused() -> bool {
        true
    }

    /// A touch never takes the official content from the read: what the
    /// preview captured stays (a read that moved it invalidates the
    /// preview instead).
    fn refresh_pin(_: &mut ResultRelayDraft, _: &Option<ResultCtx>) {}
}

/// Opening the result preview: it captures the official content the read
/// shows, into the draft too (what the request carries). While a request of
/// the form is in flight or unconfirmed the draft keeps what it was sent
/// with, and the preview shows that.
pub(crate) fn open_preview(forms: ClientRelayForms, current: Option<ResultCtx>) {
    let mut model = forms.result.slot(Uuid::nil()).model;
    let unsettled = model.peek().unsettled();
    if !unsettled {
        if let Some(ctx) = current {
            model.write().draft.captured = Some(ctx);
        }
    }
    let captured = if unsettled {
        model.peek().draft.captured
    } else {
        current
    };
    let mut preview = forms.preview;
    preview.set(Some(captured.map_or(PreviewState::Invalidated, |ctx| {
        PreviewState::Open(ctx.key)
    })));
}

/// The preview as drawn against the read: open only while the read shows
/// the official content it captured, else invalid (until it is closed).
pub(crate) fn preview_shown(
    preview: Option<PreviewState>,
    current: Option<ResultCtx>,
) -> Option<PreviewState> {
    match preview {
        Some(PreviewState::Open(key)) if current.map(|ctx| ctx.key) == Some(key) => {
            Some(PreviewState::Open(key))
        }
        Some(_) => Some(PreviewState::Invalidated),
        None => None,
    }
}

// ── A client response ──────────────────────────────────────────────────────

/// The relation choices to the current response, by their value.
pub(crate) const LATER_RESPONSE: &str = "later_response";
pub(crate) const CORRECTION: &str = "correction";

const OUTCOMES: [ClientReviewOutcomeWire; 4] = [
    ClientReviewOutcomeWire::Accepted,
    ClientReviewOutcomeWire::ConditionallyAccepted,
    ClientReviewOutcomeWire::NotAccepted,
    ClientReviewOutcomeWire::ChangeRequested,
];

/// The outcome a select value names (the wire's snake_case token).
pub(crate) fn outcome_of(value: &str) -> Option<ClientReviewOutcomeWire> {
    OUTCOMES
        .into_iter()
        .find(|outcome| outcome_attr(*outcome) == value)
}

/// The outcome choices, by their wire value and their label; none is
/// chosen for the member.
pub(crate) fn outcome_options(t: Text) -> Vec<(String, String)> {
    OUTCOMES
        .into_iter()
        .map(|outcome| {
            let label = match outcome {
                ClientReviewOutcomeWire::Accepted => Msg::OutcomeOptionAccepted,
                ClientReviewOutcomeWire::ConditionallyAccepted => {
                    Msg::OutcomeOptionConditionallyAccepted
                }
                ClientReviewOutcomeWire::NotAccepted => Msg::OutcomeOptionNotAccepted,
                ClientReviewOutcomeWire::ChangeRequested => Msg::OutcomeOptionChangeRequested,
            };
            (outcome_attr(outcome).to_owned(), t.get(label).into_owned())
        })
        .collect()
}

/// The value of an evidence choice: the material's pseudonym (the anchor
/// its record has on the materials screen) and the version. No identifier
/// of a record reaches the page; the request names the material again.
pub(crate) fn review_evidence_value(candidate: &ClientReviewEvidenceCandidateWire) -> String {
    evidence_value(&candidate.material_id, candidate.version)
}

/// The value of the choice of `material_id` at `version` (see
/// [`review_evidence_value`]).
fn evidence_value(material_id: &Uuid, version: u64) -> String {
    format!("{}-v{version}", record_anchor("material", material_id))
}

/// The material an evidence value names, among the candidates on screen.
pub(crate) fn evidence_of(
    value: &str,
    candidates: &[ClientReviewEvidenceCandidateWire],
) -> Option<MaterialCitationWire> {
    candidates
        .iter()
        .find(|candidate| review_evidence_value(candidate) == value)
        .map(|candidate| MaterialCitationWire {
            material_id: candidate.material_id,
            version: candidate.version,
        })
}

/// The material an evidence choice on screen names: one of the candidates,
/// else the exact evidence of the request in flight or unconfirmed
/// (`retained`, drawn as a choice of its own until that request is
/// confirmed or refused).
pub(crate) fn evidence_choice(
    value: &str,
    candidates: &[ClientReviewEvidenceCandidateWire],
    retained: Option<&MaterialCitationWire>,
) -> Option<MaterialCitationWire> {
    evidence_of(value, candidates).or_else(|| {
        retained
            .filter(|cited| evidence_value(&cited.material_id, cited.version) == value)
            .cloned()
    })
}

/// The evidence the request of a response in flight or unconfirmed cites:
/// it stays a choice whatever a read offers, so a member who chose another
/// (or none) can choose it again and the same submit sends that request.
/// None once the request is confirmed or refused.
pub(crate) fn retained_evidence(
    model: &crate::form::FormModel<ReviewSpec>,
) -> Option<MaterialCitationWire> {
    if !model.unsettled() {
        return None;
    }
    model.retry.request.as_ref()?.evidence.clone()
}

/// What a response reads: its relay, the day the result was relayed and
/// the relay's current response (zero for none).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReviewCtx {
    pub(crate) result_relay: u64,
    pub(crate) relayed_on_micros: i64,
    pub(crate) current: u64,
}

impl ReviewCtx {
    pub(crate) fn of(relayed: &ResultRelayWire) -> Self {
        Self {
            result_relay: relayed.result_relay,
            relayed_on_micros: relayed.relayed_on_micros,
            current: relayed.reviews.last().map_or(0, |review| review.review),
        }
    }
}

/// A client response as typed: its relay and the current response its
/// first touch pinned (zero for none), the outcome, the conditions, the
/// client's words and source, the evidence (the value chosen and the
/// material it names), how it relates to the current response and why it
/// corrects it, and the marks. A field the outcome or the relation hides
/// keeps its value but is neither checked nor sent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ReviewDraft {
    pub(crate) result_relay: u64,
    pub(crate) relayed_on_micros: i64,
    pub(crate) current: u64,
    pub(crate) outcome: String,
    pub(crate) conditions: String,
    pub(crate) quote: String,
    pub(crate) speaker: String,
    pub(crate) channel: String,
    pub(crate) said_on: String,
    pub(crate) evidence: String,
    pub(crate) citation: Option<MaterialCitationWire>,
    pub(crate) relation: String,
    pub(crate) reason: String,
    pub(crate) marks: Vec<(usize, ClientContextMarkWire)>,
}

impl ReviewDraft {
    pub(crate) fn outcome(&self) -> Option<ClientReviewOutcomeWire> {
        outcome_of(&self.outcome)
    }

    /// The conditions apply only to an acceptance with conditions.
    pub(crate) fn shows_conditions(&self) -> bool {
        self.outcome() == Some(ClientReviewOutcomeWire::ConditionallyAccepted)
    }

    /// What the response changes applies only to a non-acceptance or a
    /// change request.
    pub(crate) fn shows_changes(&self) -> bool {
        matches!(
            self.outcome(),
            Some(ClientReviewOutcomeWire::NotAccepted | ClientReviewOutcomeWire::ChangeRequested)
        )
    }

    /// The relation applies only when the relay has a current response.
    pub(crate) fn shows_relation(&self) -> bool {
        self.current != 0
    }

    /// Why the record is corrected applies only to a correction.
    pub(crate) fn shows_reason(&self) -> bool {
        self.shows_relation() && self.relation == CORRECTION
    }

    /// The fields the draft draws, in order.
    pub(crate) fn fields(&self) -> Vec<RelayField> {
        let mut fields = vec![RelayField::Outcome];
        if self.shows_conditions() {
            fields.push(RelayField::Conditions);
        }
        fields.extend([
            RelayField::Quote,
            RelayField::Speaker,
            RelayField::Channel,
            RelayField::SaidOn,
            RelayField::Evidence,
        ]);
        if self.shows_relation() {
            fields.push(RelayField::Relation);
        }
        if self.shows_reason() {
            fields.push(RelayField::ReviewReason);
        }
        if self.shows_changes() {
            fields.push(RelayField::ReviewChanges);
        }
        fields
    }
}

/// Every field a client response can draw.
const REVIEW_FIELDS: [RelayField; 10] = [
    RelayField::Outcome,
    RelayField::Conditions,
    RelayField::Quote,
    RelayField::Speaker,
    RelayField::Channel,
    RelayField::SaidOn,
    RelayField::Evidence,
    RelayField::Relation,
    RelayField::ReviewReason,
    RelayField::ReviewChanges,
];

/// The client's response to result relay `result_relay`, in their own
/// words. The first touch pins the relay's current response: a later
/// response a read shows never retargets the draft.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReviewSpec;

impl FormSpec for ReviewSpec {
    type Draft = ReviewDraft;
    type Field = RelayField;
    type Edit = RelayEdit;
    type Ctx = ReviewCtx;
    type Request = RecordClientReviewWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &ReviewCtx) -> ReviewDraft {
        ReviewDraft {
            result_relay: ctx.result_relay,
            relayed_on_micros: ctx.relayed_on_micros,
            current: ctx.current,
            ..ReviewDraft::default()
        }
    }

    fn apply(draft: &mut ReviewDraft, edit: RelayEdit) -> RelayField {
        match edit {
            RelayEdit::Text(field, value) => {
                match field {
                    RelayField::Outcome => draft.outcome = value,
                    RelayField::Conditions => draft.conditions = value,
                    RelayField::Quote => draft.quote = value,
                    RelayField::Speaker => draft.speaker = value,
                    RelayField::Channel => draft.channel = value,
                    RelayField::SaidOn => draft.said_on = value,
                    RelayField::Relation => draft.relation = value,
                    RelayField::ReviewReason => draft.reason = value,
                    _ => {}
                }
                field
            }
            RelayEdit::Evidence { value, citation } => {
                draft.evidence = value;
                draft.citation = citation;
                RelayField::Evidence
            }
            RelayEdit::Mark {
                place,
                mark,
                checked,
            } => {
                apply_mark(&mut draft.marks, place, mark, checked);
                RelayField::ReviewChanges
            }
        }
    }

    /// Every problem of the fields the draft draws, in field order.
    fn validate(draft: &ReviewDraft) -> Issues<RelayField> {
        let mut found = Vec::new();
        let mut add = |field, problem: Option<Msg>| {
            if let Some(message) = problem {
                found.push(Issue { field, message });
            }
        };
        add(
            RelayField::Outcome,
            draft.outcome().is_none().then_some(Msg::ChooseOutcome),
        );
        if draft.shows_conditions() {
            add(
                RelayField::Conditions,
                text_issue(
                    &draft.conditions,
                    CONDITIONS_MAX,
                    true,
                    conditions_wording(),
                ),
            );
        }
        add(
            RelayField::Quote,
            text_issue(&draft.quote, QUOTE_MAX, true, quote_wording()),
        );
        add(
            RelayField::Speaker,
            text_issue(&draft.speaker, SPEAKER_MAX, false, speaker_wording()),
        );
        add(
            RelayField::Channel,
            channel_of(&draft.channel)
                .is_none()
                .then_some(Msg::ChooseChannel),
        );
        add(
            RelayField::SaidOn,
            match said_on(&draft.said_on) {
                None => Some(Msg::ReviewDateFormat),
                Some(day) if day < day_of(draft.relayed_on_micros) => Some(Msg::SaidBeforeRelay),
                Some(_) => None,
            },
        );
        add(
            RelayField::Evidence,
            (!draft.evidence.is_empty() && draft.citation.is_none()).then_some(Msg::NoSuchEvidence),
        );
        if draft.shows_relation() {
            add(
                RelayField::Relation,
                (draft.relation != LATER_RESPONSE && draft.relation != CORRECTION).then_some(
                    Msg::ChooseRelation {
                        review: draft.current,
                    },
                ),
            );
        }
        if draft.shows_reason() {
            add(
                RelayField::ReviewReason,
                text_issue(&draft.reason, REASON_MAX, true, review_reason_wording()),
            );
        }
        if draft.shows_changes() && draft.marks.len() > MAX_MARKS {
            add(RelayField::ReviewChanges, Some(Msg::TooManyMarks));
        }
        Issues::new(found)
    }

    /// The outcome and the relation decide which fields apply.
    fn revalidates(field: RelayField) -> bool {
        matches!(field, RelayField::Outcome | RelayField::Relation)
    }

    /// What the visible fields say; a hidden field is not sent.
    fn request(topic_id: Uuid, draft: &ReviewDraft) -> RecordClientReviewWire {
        let said = said_of(&draft.quote, &draft.speaker, &draft.channel, &draft.said_on);
        let replaces = if !draft.shows_relation() {
            None
        } else if draft.relation == LATER_RESPONSE {
            Some(ClientReviewReplacesRequestWire::LaterResponse {
                review: draft.current,
            })
        } else if draft.relation == CORRECTION {
            Some(ClientReviewReplacesRequestWire::Correction {
                review: draft.current,
                reason: draft.reason.trim().to_owned(),
            })
        } else {
            None
        };
        RecordClientReviewWire {
            command_id: Uuid::nil(),
            topic_id,
            result_relay: draft.result_relay,
            // A valid draft has one; a draft that failed the rules is never
            // turned into a request.
            outcome: draft
                .outcome()
                .unwrap_or(ClientReviewOutcomeWire::NotAccepted),
            conditions: draft
                .shows_conditions()
                .then(|| draft.conditions.trim().to_owned()),
            quote: said.quote,
            speaker: said.speaker,
            channel: said.channel,
            source_time_micros: said.source_time_micros,
            evidence: draft
                .citation
                .clone()
                .filter(|_| !draft.evidence.is_empty()),
            replaces,
            changes: if draft.shows_changes() {
                draft.marks.iter().map(|(_, mark)| *mark).collect()
            } else {
                Vec::new()
            },
        }
    }

    fn field_id(field: RelayField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<RelayField> {
        server_field_among(refusal, &REVIEW_FIELDS)
    }

    /// A refusal is tied to a field the draft draws.
    fn server_field_in(draft: &ReviewDraft, refusal: Rejection) -> Option<RelayField> {
        server_field_among(refusal, &draft.fields())
    }

    fn forgets_refused() -> bool {
        true
    }
}

/// Before a submit of a response: a fresh submit pins the draft, sends
/// each visible mark at the version on screen and cites only a material
/// version `evidence` (the choices on screen) offers — a chosen version no
/// read offers any more names no material, so the rules stop the submit;
/// while a request is in flight or unconfirmed the draft is left as it was
/// sent (its evidence exactly as chosen), and a mark the member unchecked
/// and checked again goes back to the version it was sent at (see
/// [`prepare_statement_submit`]).
pub(crate) fn prepare_review_submit(
    model: &mut crate::form::FormModel<ReviewSpec>,
    ctx: &ReviewCtx,
    candidates: &[Candidate],
    evidence: &[ClientReviewEvidenceCandidateWire],
) {
    if !model.unsettled() {
        model.pin(ctx);
        marks_at_versions(&mut model.draft.marks, candidates);
        model.draft.citation = evidence_of(&model.draft.evidence, evidence);
    } else if let Some(request) = &model.retry.request {
        marks_as_retained(&mut model.draft.marks, request.sent_marks());
    }
}

/// Submits a response (see [`prepare_review_submit`]).
fn submit_review(
    form: &crate::form::FormHandle<ReviewSpec>,
    ctx: &ReviewCtx,
    candidates: &[Candidate],
    evidence: &[ClientReviewEvidenceCandidateWire],
) {
    let mut model = form.slot.model;
    prepare_review_submit(&mut model.write(), ctx, candidates, evidence);
    form.submit(ctx);
}

// ── The requests ───────────────────────────────────────────────────────────

macro_rules! relay_command {
    ($($wire:ty),*) => {$(
        impl Command for $wire {
            fn command_id(&self) -> Uuid {
                self.command_id
            }
            fn with_command_id(self, command_id: Uuid) -> Self {
                Self { command_id, ..self }
            }
        }
    )*};
}

relay_command!(
    PoseClientQuestionWire,
    RecordClientAnswerWire,
    RecordClientOpinionWire,
    CorrectClientStatementWire,
    SupersedeClientStatementWire,
    RecordClientQuestionRelayedWire,
    RecordClientNoResponseWire,
    RecordResultReviewRelayWire,
    RecordClientReviewWire
);

impl FormRequest for PoseClientQuestionWire {
    type Receipt = ClientRelayResultWire;

    async fn send(self) -> Result<ClientRelayResultWire, ServerFnError> {
        pose_client_question(self).await
    }

    /// The new question.
    fn landing(&self, receipt: &ClientRelayResultWire) -> Option<Landing> {
        Some(Landing::ClientQuestion {
            question: receipt.question,
        })
    }
}

impl FormRequest for RecordClientAnswerWire {
    type Receipt = ClientRelayResultWire;

    async fn send(self) -> Result<ClientRelayResultWire, ServerFnError> {
        record_client_answer(self).await
    }

    /// The new statement (a recorded answer's receipt names it).
    fn landing(&self, receipt: &ClientRelayResultWire) -> Option<Landing> {
        receipt
            .statement
            .map(|statement| Landing::ClientStatement { statement })
    }
}

impl FormRequest for RecordClientOpinionWire {
    type Receipt = ClientOpinionResultWire;

    async fn send(self) -> Result<ClientOpinionResultWire, ServerFnError> {
        record_client_opinion(self).await
    }

    fn landing(&self, receipt: &ClientOpinionResultWire) -> Option<Landing> {
        Some(Landing::ClientStatement {
            statement: receipt.statement,
        })
    }
}

impl FormRequest for CorrectClientStatementWire {
    type Receipt = ClientCorrectionResultWire;

    async fn send(self) -> Result<ClientCorrectionResultWire, ServerFnError> {
        correct_client_statement(self).await
    }

    /// The statement, once the read shows it at the corrected wording.
    fn landing(&self, receipt: &ClientCorrectionResultWire) -> Option<Landing> {
        Some(Landing::ClientCorrected {
            statement: receipt.statement,
            version: receipt.version,
        })
    }
}

impl FormRequest for SupersedeClientStatementWire {
    type Receipt = ClientSupersessionResultWire;

    async fn send(self) -> Result<ClientSupersessionResultWire, ServerFnError> {
        supersede_client_statement(self).await
    }

    /// The new statement that supersedes the old one.
    fn landing(&self, receipt: &ClientSupersessionResultWire) -> Option<Landing> {
        Some(Landing::ClientStatement {
            statement: receipt.statement,
        })
    }
}

impl FormRequest for RecordClientQuestionRelayedWire {
    type Receipt = ClientQuestionRelayedResultWire;

    async fn send(self) -> Result<ClientQuestionRelayedResultWire, ServerFnError> {
        record_client_question_relayed(self).await
    }

    fn landing(&self, receipt: &ClientQuestionRelayedResultWire) -> Option<Landing> {
        Some(Landing::ClientRelayed {
            relay: receipt.relay,
        })
    }
}

/// A recorded no response's receipt and the relay its request named (the
/// success sentence names it; the server's receipt does not).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoResponseReceipt {
    pub(crate) result: ClientNoResponseResultWire,
    pub(crate) relay: u64,
}

impl FormRequest for RecordClientNoResponseWire {
    type Receipt = NoResponseReceipt;

    async fn send(self) -> Result<NoResponseReceipt, ServerFnError> {
        let relay = self.relay;
        record_client_no_response(self)
            .await
            .map(|result| NoResponseReceipt { result, relay })
    }

    fn landing(&self, receipt: &NoResponseReceipt) -> Option<Landing> {
        Some(Landing::ClientNoResponse {
            no_response: receipt.result.no_response,
        })
    }
}

impl FormRequest for RecordResultReviewRelayWire {
    type Receipt = ResultReviewRelayResultWire;

    async fn send(self) -> Result<ResultReviewRelayResultWire, ServerFnError> {
        record_result_review_relay(self).await
    }

    fn landing(&self, receipt: &ResultReviewRelayResultWire) -> Option<Landing> {
        Some(Landing::ClientResultRelay {
            result_relay: receipt.result_relay,
        })
    }
}

impl FormRequest for RecordClientReviewWire {
    type Receipt = ClientReviewResultWire;

    async fn send(self) -> Result<ClientReviewResultWire, ServerFnError> {
        record_client_review(self).await
    }

    fn landing(&self, receipt: &ClientReviewResultWire) -> Option<Landing> {
        Some(Landing::ClientReview {
            review: receipt.review,
        })
    }
}

// ── The frame's stores ─────────────────────────────────────────────────────

/// What a result preview captured when it opened: the official version and
/// where it stood. The result relay request carries exactly these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PreviewKey {
    pub(crate) official_version: u64,
    pub(crate) agreement: Option<OfficialAgreementStateWire>,
}

impl PreviewKey {
    pub(crate) fn of(official: &ClientRelayOfficialWire) -> Self {
        Self {
            official_version: official.official_version,
            agreement: official.agreement,
        }
    }
}

/// An open result preview, or one a later read made invalid: it stays
/// invalid until the member closes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PreviewState {
    Open(PreviewKey),
    Invalidated,
}

/// Which client relay form a receipt confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RelayFormKind {
    Pose,
    Answer,
    Opinion,
    Correct,
    Later,
    Relay,
    NoResponse,
    ResultRelay,
    Review,
}

/// What the server answered a confirmed client relay command with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RelayReceipt {
    Posed(ClientRelayResultWire),
    Answered(ClientRelayResultWire),
    Opinion(ClientOpinionResultWire),
    Corrected(ClientCorrectionResultWire),
    Later(ClientSupersessionResultWire),
    Relayed(ClientQuestionRelayedResultWire),
    NoResponse(NoResponseReceipt),
    ResultRelayed(ResultReviewRelayResultWire),
    Reviewed(ClientReviewResultWire),
}

impl RelayReceipt {
    /// The success sentence: what the server recorded.
    pub(crate) fn outcome(&self) -> Msg {
        match self {
            RelayReceipt::Posed(result) => Msg::QuestionSaved {
                question: result.question,
            },
            RelayReceipt::Answered(result) => Msg::AnswerRecorded {
                question: result.question,
                statement: result.statement.unwrap_or_default(),
                context: result.context_topic_version,
            },
            RelayReceipt::Opinion(result) => Msg::OpinionRecorded {
                statement: result.statement,
                context: result.context_topic_version,
            },
            RelayReceipt::Corrected(result) => Msg::ClientStatementCorrected {
                statement: result.statement,
                version: result.version,
                context: result.context_topic_version,
            },
            RelayReceipt::Later(result) => Msg::LaterRecorded {
                statement: result.statement,
                supersedes: result.supersedes,
                context: result.context_topic_version,
            },
            RelayReceipt::Relayed(result) => Msg::RelayRecorded {
                relay: result.relay,
                question: result.question,
            },
            RelayReceipt::NoResponse(receipt) => Msg::NoResponseRecorded {
                question: receipt.result.question,
                relay: receipt.relay,
            },
            RelayReceipt::ResultRelayed(result) => Msg::ResultRelayRecorded {
                relay: result.result_relay,
                official_version: result.official_version,
            },
            RelayReceipt::Reviewed(result) => Msg::ReviewRecorded {
                relay: result.result_relay,
                review: result.review,
                context: result.context_topic_version,
            },
        }
    }
}

/// The success sentence of form `form` without a receipt (never shown: the
/// sentence appears only after a confirmed record).
fn outcome_without_receipt(form: RelayFormKind) -> Msg {
    match form {
        RelayFormKind::Pose => Msg::QuestionSaved { question: 0 },
        RelayFormKind::Answer => Msg::AnswerRecorded {
            question: 0,
            statement: 0,
            context: None,
        },
        RelayFormKind::Opinion => Msg::OpinionRecorded {
            statement: 0,
            context: None,
        },
        RelayFormKind::Correct => Msg::ClientStatementCorrected {
            statement: 0,
            version: 0,
            context: None,
        },
        RelayFormKind::Later => Msg::LaterRecorded {
            statement: 0,
            supersedes: 0,
            context: None,
        },
        RelayFormKind::Relay => Msg::RelayRecorded {
            relay: 0,
            question: 0,
        },
        RelayFormKind::NoResponse => Msg::NoResponseRecorded {
            question: 0,
            relay: 0,
        },
        RelayFormKind::ResultRelay => Msg::ResultRelayRecorded {
            relay: 0,
            official_version: 0,
        },
        RelayFormKind::Review => Msg::ReviewRecorded {
            relay: 0,
            review: 0,
            context: None,
        },
    }
}

/// The receipts by form and key.
pub(crate) type RelayReceipts = Signal<BTreeMap<(RelayFormKind, Uuid), RelayReceipt>>;

/// The frame's states of the S-11 forms (see [`crate::form::FormStore`]):
/// the question, the opinion and the result relay by the nil key, a
/// question's answer, relay and no response by the question's
/// [`number_key`], a statement's correction and later statement by the
/// statement's, a result relay's client response by the relay's (questions,
/// statements and relays are never removed or renumbered). `preview` is the
/// result preview and what it captured; `receipts` holds the last confirmed
/// receipt of each form, so its success sentence says what the server
/// recorded and a late confirmation only ever tells its own form.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ClientRelayForms {
    pub(crate) pose: FormStore<PoseSpec>,
    pub(crate) answer: FormStore<AnswerSpec>,
    pub(crate) opinion: FormStore<OpinionSpec>,
    pub(crate) correct: FormStore<CorrectSpec>,
    pub(crate) later: FormStore<LaterSpec>,
    pub(crate) relay: FormStore<RelaySpec>,
    pub(crate) no_response: FormStore<NoResponseSpec>,
    pub(crate) result: FormStore<ResultRelaySpec>,
    pub(crate) review: FormStore<ReviewSpec>,
    pub(crate) preview: Signal<Option<PreviewState>>,
    pub(crate) receipts: RelayReceipts,
}

/// What a confirmed command tells the frame: its receipt, for the form
/// (`form`, `key`) it confirmed.
pub(crate) fn record_receipt(
    receipts: RelayReceipts,
    form: RelayFormKind,
    key: Uuid,
    receipt: RelayReceipt,
) {
    let mut receipts = receipts;
    receipts.write().insert((form, key), receipt);
}

/// The stores of the S-11 forms, created once per topic by the topic frame;
/// a confirmed submission reads the client relay and its summary again
/// (`client_relay_revision`).
pub(crate) fn use_client_relay_forms(client_relay_revision: Signal<u64>) -> ClientRelayForms {
    let receipts: RelayReceipts = use_signal(BTreeMap::new);
    let preview = use_signal(|| None::<PreviewState>);
    let posed = use_callback(move |(key, receipt): (Uuid, ClientRelayResultWire)| {
        record_receipt(
            receipts,
            RelayFormKind::Pose,
            key,
            RelayReceipt::Posed(receipt),
        );
    });
    let answered = use_callback(move |(key, receipt): (Uuid, ClientRelayResultWire)| {
        record_receipt(
            receipts,
            RelayFormKind::Answer,
            key,
            RelayReceipt::Answered(receipt),
        );
    });
    let opinion = use_callback(move |(key, receipt): (Uuid, ClientOpinionResultWire)| {
        record_receipt(
            receipts,
            RelayFormKind::Opinion,
            key,
            RelayReceipt::Opinion(receipt),
        );
    });
    let corrected = use_callback(move |(key, receipt): (Uuid, ClientCorrectionResultWire)| {
        record_receipt(
            receipts,
            RelayFormKind::Correct,
            key,
            RelayReceipt::Corrected(receipt),
        );
    });
    let later = use_callback(
        move |(key, receipt): (Uuid, ClientSupersessionResultWire)| {
            record_receipt(
                receipts,
                RelayFormKind::Later,
                key,
                RelayReceipt::Later(receipt),
            );
        },
    );
    let relayed = use_callback(
        move |(key, receipt): (Uuid, ClientQuestionRelayedResultWire)| {
            record_receipt(
                receipts,
                RelayFormKind::Relay,
                key,
                RelayReceipt::Relayed(receipt),
            );
        },
    );
    let no_response = use_callback(move |(key, receipt): (Uuid, NoResponseReceipt)| {
        record_receipt(
            receipts,
            RelayFormKind::NoResponse,
            key,
            RelayReceipt::NoResponse(receipt),
        );
    });
    // A confirmed result relay closes its preview (only its own success
    // does), whether or not the screen shows it.
    let result_relayed =
        use_callback(move |(key, receipt): (Uuid, ResultReviewRelayResultWire)| {
            let mut preview = preview;
            preview.set(None);
            record_receipt(
                receipts,
                RelayFormKind::ResultRelay,
                key,
                RelayReceipt::ResultRelayed(receipt),
            );
        });
    let reviewed = use_callback(move |(key, receipt): (Uuid, ClientReviewResultWire)| {
        record_receipt(
            receipts,
            RelayFormKind::Review,
            key,
            RelayReceipt::Reviewed(receipt),
        );
    });
    ClientRelayForms {
        pose: use_form_store_with(client_relay_revision, Some(posed)),
        answer: use_form_store_with(client_relay_revision, Some(answered)),
        opinion: use_form_store_with(client_relay_revision, Some(opinion)),
        correct: use_form_store_with(client_relay_revision, Some(corrected)),
        later: use_form_store_with(client_relay_revision, Some(later)),
        relay: use_form_store_with(client_relay_revision, Some(relayed)),
        no_response: use_form_store_with(client_relay_revision, Some(no_response)),
        result: use_form_store_with(client_relay_revision, Some(result_relayed)),
        review: use_form_store_with(client_relay_revision, Some(reviewed)),
        preview,
        receipts,
    }
}

impl ClientRelayForms {
    /// An explicit read again of the client relay read, seen by the frame
    /// whether or not the client relay screen shows the forms. A result
    /// relay draft it discards takes what its preview captured with it, so
    /// the preview and its form close: opening it again captures what the
    /// read shows then (a preview left open would send no official version).
    pub(crate) fn observe_reload(self, generation: u64) {
        self.pose.observe_reload(generation);
        self.answer.observe_reload(generation);
        self.opinion.observe_reload(generation);
        self.correct.observe_reload(generation);
        self.later.observe_reload(generation);
        self.relay.observe_reload(generation);
        self.no_response.observe_reload(generation);
        // A preview is opened through the result relay's state, so asking
        // for that state here never makes one.
        let result = self
            .preview
            .peek()
            .is_some()
            .then(|| self.result.slot(Uuid::nil()));
        let conflicted = result.is_some_and(|slot| slot.model.peek().retry.conflicted);
        self.result.observe_reload(generation);
        if let Some(slot) = result {
            if conflicted && !slot.model.peek().retry.conflicted {
                let (mut on_demand, mut preview) = (slot.on_demand, self.preview);
                on_demand.write().closed();
                preview.set(None);
            }
        }
        self.review.observe_reload(generation);
    }

    /// What a read of the client relay does to an open result preview: once
    /// it shows another official version or standing (or none), the preview
    /// is invalid for good, whether or not the screen shows it.
    pub(crate) fn invalidate_preview(self, data: &ClientRelayWire) {
        let current = data.official.as_ref().map(PreviewKey::of);
        let mut preview = self.preview;
        let opened = *preview.peek();
        if let Some(PreviewState::Open(opened)) = opened {
            if Some(opened) != current {
                preview.set(Some(PreviewState::Invalidated));
            }
        }
    }

    /// What a coded refusal of the topic does: nothing protected stays.
    pub(crate) fn reset(self) {
        self.pose.reset();
        self.answer.reset();
        self.opinion.reset();
        self.correct.reset();
        self.later.reset();
        self.relay.reset();
        self.no_response.reset();
        self.result.reset();
        self.review.reset();
        let mut preview = self.preview;
        preview.set(None);
        let mut receipts = self.receipts;
        receipts.write().clear();
    }

    /// The success sentence of form (`form`, `key`): what its last confirmed
    /// receipt says the server recorded.
    pub(crate) fn outcome(self, form: RelayFormKind, key: Uuid) -> Msg {
        self.receipts
            .read()
            .get(&(form, key))
            .map_or_else(|| outcome_without_receipt(form), RelayReceipt::outcome)
    }

    /// Whether a form of question `question` other than `own` is in flight
    /// or unconfirmed.
    pub(crate) fn question_unsettled(self, question: u64, own: RelayFormKind) -> bool {
        let key = number_key(question);
        (own != RelayFormKind::Answer && self.answer.slot(key).model.read().unsettled())
            || (own != RelayFormKind::Relay && self.relay.slot(key).model.read().unsettled())
            || (own != RelayFormKind::NoResponse
                && self.no_response.slot(key).model.read().unsettled())
    }

    /// Whether a form of statement `statement` other than `own` is in flight
    /// or unconfirmed.
    pub(crate) fn statement_unsettled(self, statement: u64, own: RelayFormKind) -> bool {
        let key = number_key(statement);
        (own != RelayFormKind::Correct && self.correct.slot(key).model.read().unsettled())
            || (own != RelayFormKind::Later && self.later.slot(key).model.read().unsettled())
    }

    /// Whether the result relay is in flight or unconfirmed: no response
    /// form of the result review opens meanwhile.
    pub(crate) fn result_unsettled(self) -> bool {
        self.result.slot(Uuid::nil()).model.read().unsettled()
    }

    /// Whether a client response of any result relay is in flight or
    /// unconfirmed: the result relay does not open meanwhile. `shown` are
    /// the result relays the read shows: their response forms' states are
    /// made first, so a component that asks follows a relay a read added
    /// even before its response form is drawn.
    pub(crate) fn reviews_unsettled(self, shown: &[u64]) -> bool {
        for relay in shown {
            let _ = self.review.slot(number_key(*relay));
        }
        !self.review.unsettled().is_empty()
    }
}

/// The frame's watch on the client relay read: each explicit read again it
/// applies reaches the forms, and each read reaches the result preview,
/// whichever screen is shown.
pub(crate) fn use_client_relay_reload(
    forms: ClientRelayForms,
    client_relay: PanelRead<ClientRelaySnapshot>,
) {
    let snapshot = client_relay.snapshot();
    let reload = snapshot.as_ref().map(|snapshot| snapshot.reload);
    use_effect(use_reactive!(|reload| {
        if let Some(generation) = reload {
            forms.observe_reload(generation);
        }
    }));
    let data = snapshot.map(|snapshot| snapshot.data.clone());
    use_effect(use_reactive!(|data| {
        if let Some(data) = data {
            forms.invalidate_preview(&data);
        }
    }));
}

/// The landing reads of a client relay form: the client relay read it
/// lands in.
pub(crate) fn relay_reads(data: Rc<ClientRelayWire>) -> LandingReads {
    relay_reads_of(Some(data))
}

/// [`relay_reads`] of a screen that may have no read yet.
fn relay_reads_of(data: Option<Rc<ClientRelayWire>>) -> LandingReads {
    LandingReads {
        workbench: None,
        understanding: None,
        agreement: None,
        session: None,
        sent: None,
        incoming: None,
        concepts: None,
        impact: None,
        executions: None,
        artifacts: None,
        handoff: None,
        client_relay: data,
        sharing_policy: None,
        notifications: None,
    }
}

/// Why a form of a record cannot open now: another form of the same record
/// is in flight or unconfirmed (never while the form itself is).
fn sibling_block(own_unsettled: bool, sibling_unsettled: bool) -> Option<Msg> {
    (sibling_unsettled && !own_unsettled).then_some(Msg::ConfirmEarlierFirst)
}

// ── The forms as drawn ─────────────────────────────────────────────────────

/// The error sentence of `field` among `issues`, as the screen says it.
fn error_of(t: Text, issues: &Issues<RelayField>, field: RelayField) -> Option<String> {
    issues
        .message_of(field)
        .map(|message| t.get(message.clone()).into_owned())
}

/// A question as drawn: the question, then who sees it before the submit.
#[component]
pub(crate) fn QuestionView(
    base: String,
    draft: QuestionDraft,
    issues: Issues<RelayField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<RelayEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::PoseFormName).into_owned(),
            submit: t.get(Msg::SaveQuestion).into_owned(),
            working: t.get(Msg::RelaySaving).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::PoseHelp).into_owned(),
            InputControl {
                id: RelayField::Question.id(&base),
                label: t.get(Msg::ClientQuestionField).into_owned(),
                multiline: true,
                value: draft.question.clone(),
                error: error_of(t, &issues, RelayField::Question),
                oninput: move |event: FormEvent| onedit.call(RelayEdit::Text(RelayField::Question, event.value())),
            }
        }
    }
}

/// The client's words, who said it, the channel and the day: the fields an
/// answer, an opinion, a later statement and a correction share.
#[component]
pub(crate) fn StatementFieldsView(
    base: String,
    quote: String,
    speaker: String,
    channel: String,
    said_on: String,
    issues: Issues<RelayField>,
    #[props(default)] onedit: EventHandler<RelayEdit>,
) -> Element {
    let t = use_text();
    let text = move |field: RelayField| {
        move |event: FormEvent| onedit.call(RelayEdit::Text(field, event.value()))
    };
    rsx! {
        InputControl {
            id: RelayField::Quote.id(&base),
            label: t.get(Msg::QuoteField).into_owned(),
            multiline: true,
            value: quote,
            error: error_of(t, &issues, RelayField::Quote),
            oninput: text(RelayField::Quote),
        }
        InputControl {
            id: RelayField::Speaker.id(&base),
            label: t.get(Msg::SpeakerField).into_owned(),
            value: speaker,
            error: error_of(t, &issues, RelayField::Speaker),
            oninput: text(RelayField::Speaker),
        }
        SelectControl {
            id: RelayField::Channel.id(&base),
            label: t.get(Msg::ChannelField).into_owned(),
            options: channel_options(t),
            value: channel,
            placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
            error: error_of(t, &issues, RelayField::Channel),
            onchange: text(RelayField::Channel),
        }
        InputControl {
            id: RelayField::SaidOn.id(&base),
            label: t.get(Msg::SaidOnField).into_owned(),
            value: said_on,
            error: error_of(t, &issues, RelayField::SaidOn),
            oninput: text(RelayField::SaidOn),
        }
    }
}

/// The optional marks: what the client's words change (or, for a client
/// response, what the response changes), from this topic's claims,
/// invariants and decision. A checked record stays checked through a read
/// that moves its version; it is sent at the version it was checked at.
/// Without a read (`unread`) no record is listed; marks a retained request
/// carries are said to be kept.
#[component]
pub(crate) fn ChangesGroup(
    base: String,
    candidates: Vec<Candidate>,
    marks: Vec<(usize, ClientContextMarkWire)>,
    issues: Issues<RelayField>,
    #[props(default)] review: bool,
    #[props(default)] unread: bool,
    #[props(default)] onedit: EventHandler<RelayEdit>,
) -> Element {
    let t = use_text();
    let (field, legend, hint) = if review {
        (
            RelayField::ReviewChanges,
            Msg::ReviewChangesLegend,
            Msg::ReviewChangesHelp,
        )
    } else {
        (RelayField::Changes, Msg::ChangesLegend, Msg::ChangesHelp)
    };
    let id = field.id(&base);
    rsx! {
        ChoiceGroup {
            id: id.clone(),
            legend: t.get(legend).into_owned(),
            hint: t.get(hint).into_owned(),
            error: error_of(t, &issues, field),
            if unread {
                if !marks.is_empty() {
                    p { id: "{id}-kept", class: "type-meta", "{t.get(Msg::RetainedMarksKept)}" }
                }
            } else if candidates.is_empty() {
                p { id: "{id}-none", class: "type-meta", "{t.get(Msg::NoMarkCandidates)}" }
            }
            for candidate in candidates {
                CheckOption {
                    key: "{candidate.place}",
                    id: "{base}-mark-{candidate.place}",
                    label: t.get(candidate.label.clone()).into_owned(),
                    checked: marks.iter().any(|(_, kept)| same_record(kept, &candidate.mark)),
                    onchange: move |event: FormEvent| onedit.call(RelayEdit::Mark {
                        place: candidate.place,
                        mark: candidate.mark,
                        checked: event.checked(),
                    }),
                }
            }
        }
    }
}

/// Which statement form a [`StatementView`] draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatementKind {
    /// The answer to a question.
    Answer,
    Opinion,
    /// The later statement superseding a statement.
    Later,
}

/// An answer, an opinion or a later statement as drawn: the client's words
/// and source, the optional marks, then who sees it before the submit.
#[component]
pub(crate) fn StatementView(
    base: String,
    kind: StatementKind,
    draft: StatementDraft,
    candidates: Vec<Candidate>,
    issues: Issues<RelayField>,
    status: Option<FormStatus>,
    busy: bool,
    /// Without a read: no records to mark are listed ([`ChangesGroup`]).
    #[props(default)]
    unread: bool,
    /// The form's opening button says why it waits: the submit sends nothing.
    #[props(default)]
    blocked: bool,
    #[props(default)] onedit: EventHandler<RelayEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let (name, submit, note) = match kind {
        StatementKind::Answer => (
            Msg::AnswerFormName {
                question: draft.target,
            },
            Msg::RecordAnswer,
            Msg::ClientAnswerHelp,
        ),
        StatementKind::Opinion => (Msg::OpinionFormName, Msg::RecordOpinion, Msg::OpinionHelp),
        StatementKind::Later => (
            Msg::LaterFormName,
            Msg::RecordLater,
            Msg::LaterHelp {
                statement: draft.target,
            },
        ),
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(name).into_owned(),
            submit: t.get(submit).into_owned(),
            working: t.get(Msg::RelayRecording).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(note).into_owned(),
            blocked_by: blocked.then(|| opener_reason_id(&base)),
            StatementFieldsView {
                base: base.clone(),
                quote: draft.quote.clone(),
                speaker: draft.speaker.clone(),
                channel: draft.channel.clone(),
                said_on: draft.said_on.clone(),
                issues: issues.clone(),
                onedit,
            }
            ChangesGroup { base, candidates, marks: draft.marks.clone(), issues, unread, onedit }
        }
    }
}

/// A correction as drawn: the whole new wording (starting from the current
/// one) and why, then who can correct it before the submit.
#[component]
pub(crate) fn CorrectView(
    base: String,
    draft: CorrectDraft,
    /// Who recorded the statement; `None` when the read does not show it.
    recorder: Option<String>,
    issues: Issues<RelayField>,
    status: Option<FormStatus>,
    busy: bool,
    /// The form's opening button says why it waits: the submit sends nothing.
    #[props(default)]
    blocked: bool,
    #[props(default)] onedit: EventHandler<RelayEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::CorrectFormName).into_owned(),
            submit: t.get(Msg::CorrectRecord).into_owned(),
            working: t.get(Msg::RelayCorrecting).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(recorder.map_or(Msg::CorrectHelpRetained, |recorder| Msg::CorrectHelp { recorder })).into_owned(),
            blocked_by: blocked.then(|| opener_reason_id(&base)),
            StatementFieldsView {
                base: base.clone(),
                quote: draft.quote.clone(),
                speaker: draft.speaker.clone(),
                channel: draft.channel.clone(),
                said_on: draft.said_on.clone(),
                issues: issues.clone(),
                onedit,
            }
            InputControl {
                id: RelayField::Reason.id(&base),
                label: t.get(Msg::CorrectionReasonField).into_owned(),
                multiline: true,
                value: draft.reason.clone(),
                error: error_of(t, &issues, RelayField::Reason),
                oninput: move |event: FormEvent| onedit.call(RelayEdit::Text(RelayField::Reason, event.value())),
            }
        }
    }
}

/// A relay as drawn: the channel and the day, then what relaying records
/// before the submit.
#[component]
pub(crate) fn RelayView(
    base: String,
    draft: RelayDraft,
    issues: Issues<RelayField>,
    status: Option<FormStatus>,
    busy: bool,
    /// The form's opening button says why it waits: the submit sends nothing.
    #[props(default)]
    blocked: bool,
    #[props(default)] onedit: EventHandler<RelayEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::RelayFormName { question: draft.question }).into_owned(),
            submit: t.get(Msg::RecordRelay).into_owned(),
            working: t.get(Msg::RelayRecording).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::RelayHelp).into_owned(),
            blocked_by: blocked.then(|| opener_reason_id(&base)),
            SelectControl {
                id: RelayField::Channel.id(&base),
                label: t.get(Msg::ChannelField).into_owned(),
                options: channel_options(t),
                value: draft.channel.clone(),
                placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                error: error_of(t, &issues, RelayField::Channel),
                onchange: move |event: FormEvent| onedit.call(RelayEdit::Text(RelayField::Channel, event.value())),
            }
            InputControl {
                id: RelayField::RelayedOn.id(&base),
                label: t.get(Msg::RelayedOnField).into_owned(),
                value: draft.relayed_on.clone(),
                error: error_of(t, &issues, RelayField::RelayedOn),
                oninput: move |event: FormEvent| onedit.call(RelayEdit::Text(RelayField::RelayedOn, event.value())),
            }
        }
    }
}

/// A no response as drawn: the day checked and why, then which relay it is
/// for (the pinned one) before the submit.
#[component]
pub(crate) fn NoResponseView(
    base: String,
    draft: NoResponseDraft,
    relay: u64,
    issues: Issues<RelayField>,
    status: Option<FormStatus>,
    busy: bool,
    /// The form's opening button says why it waits: the submit sends nothing.
    #[props(default)]
    blocked: bool,
    #[props(default)] onedit: EventHandler<RelayEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::NoResponseFormName { question: draft.question }).into_owned(),
            submit: t.get(Msg::RecordNoResponse).into_owned(),
            working: t.get(Msg::RelayRecording).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::NoResponseHelp { relay }).into_owned(),
            blocked_by: blocked.then(|| opener_reason_id(&base)),
            InputControl {
                id: RelayField::CheckedOn.id(&base),
                label: t.get(Msg::CheckedOnField).into_owned(),
                value: draft.checked_on.clone(),
                error: error_of(t, &issues, RelayField::CheckedOn),
                oninput: move |event: FormEvent| onedit.call(RelayEdit::Text(RelayField::CheckedOn, event.value())),
            }
            InputControl {
                id: RelayField::NoResponseReason.id(&base),
                label: t.get(Msg::NoResponseReasonField).into_owned(),
                multiline: true,
                value: draft.reason.clone(),
                error: error_of(t, &issues, RelayField::NoResponseReason),
                oninput: move |event: FormEvent| onedit.call(RelayEdit::Text(RelayField::NoResponseReason, event.value())),
            }
        }
    }
}

/// A result relay as drawn: the channel and the day it was relayed.
#[component]
pub(crate) fn ResultRelayView(
    draft: ResultRelayDraft,
    issues: Issues<RelayField>,
    status: Option<FormStatus>,
    busy: bool,
    /// The form's opening button says why it waits: the submit sends nothing.
    #[props(default)]
    blocked: bool,
    /// The preview's boundary sentence, while the preview shows it.
    #[props(default)]
    described_by: Option<String>,
    #[props(default)] onedit: EventHandler<RelayEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        FormShell {
            base: RESULT_BASE.to_owned(),
            name: t.get(Msg::ResultRelayFormName).into_owned(),
            submit: t.get(Msg::RecordResultRelay).into_owned(),
            working: t.get(Msg::RelayRecording).into_owned(),
            busy,
            status,
            onsubmit,
            blocked_by: blocked.then(|| opener_reason_id(RESULT_BASE)),
            described_by,
            SelectControl {
                id: RelayField::Channel.id(RESULT_BASE),
                label: t.get(Msg::ChannelField).into_owned(),
                options: channel_options(t),
                value: draft.channel.clone(),
                placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                error: error_of(t, &issues, RelayField::Channel),
                onchange: move |event: FormEvent| onedit.call(RelayEdit::Text(RelayField::Channel, event.value())),
            }
            InputControl {
                id: RelayField::RelayedOn.id(RESULT_BASE),
                label: t.get(Msg::RelayedOnField).into_owned(),
                value: draft.relayed_on.clone(),
                error: error_of(t, &issues, RelayField::RelayedOn),
                oninput: move |event: FormEvent| onedit.call(RelayEdit::Text(RelayField::RelayedOn, event.value())),
            }
        }
    }
}

/// What a response binds to: the relayed official version, and whether it
/// is a past one.
pub(crate) fn review_binding(relayed: &ResultRelayWire) -> Msg {
    let (official_version, relay) = (relayed.official_version, relayed.result_relay);
    match relayed.currency {
        ResultRelayCurrencyWire::Replaced {
            current_official_version,
        } => Msg::ReviewBindingPast {
            official_version,
            relay,
            current: current_official_version,
        },
        ResultRelayCurrencyWire::Current | ResultRelayCurrencyWire::ReconsideredSince { .. } => {
            Msg::ReviewBinding {
                official_version,
                relay,
            }
        }
    }
}

/// A client response as drawn: what it binds to, the outcome (no default),
/// the conditions for an acceptance with conditions, the client's words and
/// source, the optional evidence (pseudonymous values), how it relates to
/// the current response the draft was started against and why it corrects
/// it, and what a non-acceptance or change request changes; then what
/// recording it does before the submit. A field that does not apply is not
/// drawn (its value stays in the draft).
#[component]
pub(crate) fn ReviewView(
    base: String,
    draft: ReviewDraft,
    binding: Msg,
    candidates: Vec<Candidate>,
    evidence: Vec<ClientReviewEvidenceCandidateWire>,
    issues: Issues<RelayField>,
    status: Option<FormStatus>,
    busy: bool,
    /// Without a read: no materials to cite and no records to mark are
    /// listed; evidence a retained request carries is said to be kept.
    #[props(default)]
    unread: bool,
    /// The draft is that of a request in flight or unconfirmed: a chosen
    /// material the read no longer offers is kept for its resend.
    #[props(default)]
    unsettled: bool,
    /// The exact evidence the request in flight or unconfirmed cites (see
    /// [`retained_evidence`]): a choice of its own while the draft chose
    /// another or none, so the member can choose it again.
    #[props(default)]
    retained: Option<MaterialCitationWire>,
    /// The form's opening button says why it waits: the submit sends nothing.
    #[props(default)]
    blocked: bool,
    #[props(default)] onedit: EventHandler<RelayEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let text = move |field: RelayField| {
        move |event: FormEvent| onedit.call(RelayEdit::Text(field, event.value()))
    };
    let mut evidence_options: Vec<(String, String)> = evidence
        .iter()
        .map(|candidate| {
            (
                review_evidence_value(candidate),
                t.get(Msg::EvidenceOption {
                    title: candidate.title.clone(),
                    version: candidate.version,
                })
                .into_owned(),
            )
        })
        .collect();
    // A chosen material version the choices no longer offer stays chosen
    // and is said to be unavailable: never submitted unseen (a fresh submit
    // cites only what is offered), cleared or replaced by another choice.
    let unavailable = !draft.evidence.is_empty()
        && !evidence_options
            .iter()
            .any(|(value, _)| *value == draft.evidence);
    if unavailable {
        evidence_options.push((
            draft.evidence.clone(),
            t.get(Msg::EvidenceUnavailableOption).into_owned(),
        ));
    }
    let evidence_hint = unavailable.then(|| {
        t.get(if unsettled {
            Msg::EvidenceUnavailableKept
        } else {
            Msg::EvidenceUnavailable
        })
        .into_owned()
    });
    // The evidence of the request in flight or unconfirmed stays a choice
    // until that request is confirmed or refused: the member who chose
    // another or none can choose it again and send the same request.
    let restorable = retained
        .as_ref()
        .map(|cited| evidence_value(&cited.material_id, cited.version))
        .filter(|value| !evidence_options.iter().any(|(shown, _)| shown == value));
    if let Some(value) = &restorable {
        evidence_options.push((
            value.clone(),
            t.get(Msg::RetainedEvidenceOption).into_owned(),
        ));
    }
    let current = draft.current;
    let relation_options = vec![
        (
            LATER_RESPONSE.to_owned(),
            t.get(Msg::RelationLater).into_owned(),
        ),
        (
            CORRECTION.to_owned(),
            t.get(Msg::RelationCorrection { review: current })
                .into_owned(),
        ),
    ];
    let listed = evidence.clone();
    // Without a read the retained evidence is said to be kept; once the
    // draft chose another or none, the choices draw it to choose again.
    let kept_unread = unread && unsettled;
    let restoring = restorable.is_some();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::ClientReviewFormName { relay: draft.result_relay }).into_owned(),
            submit: t.get(Msg::RecordClientResponse).into_owned(),
            working: t.get(Msg::RelayRecording).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::ReviewHelp).into_owned(),
            blocked_by: blocked.then(|| opener_reason_id(&base)),
            p { id: "{base}-binding", class: "form-note", {t.get(binding).into_owned()} }
            SelectControl {
                id: RelayField::Outcome.id(&base),
                label: t.get(Msg::OutcomeField).into_owned(),
                options: outcome_options(t),
                value: draft.outcome.clone(),
                placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                error: error_of(t, &issues, RelayField::Outcome),
                onchange: text(RelayField::Outcome),
            }
            if draft.shows_conditions() {
                InputControl {
                    id: RelayField::Conditions.id(&base),
                    label: t.get(Msg::ConditionsField).into_owned(),
                    multiline: true,
                    value: draft.conditions.clone(),
                    error: error_of(t, &issues, RelayField::Conditions),
                    oninput: text(RelayField::Conditions),
                }
            }
            StatementFieldsView {
                base: base.clone(),
                quote: draft.quote.clone(),
                speaker: draft.speaker.clone(),
                channel: draft.channel.clone(),
                said_on: draft.said_on.clone(),
                issues: issues.clone(),
                onedit,
            }
            if kept_unread && !restoring {
                if !draft.evidence.is_empty() {
                    p { id: "{base}-evidence-kept", class: "type-meta", "{t.get(Msg::RetainedEvidenceKept)}" }
                }
            } else if evidence_options.is_empty() {
                p { id: "{base}-evidence-none", class: "type-meta", "{t.get(Msg::NoEvidenceCandidates)}" }
            } else {
                if evidence.is_empty() && !kept_unread {
                    p { id: "{base}-evidence-none", class: "type-meta", "{t.get(Msg::NoEvidenceCandidates)}" }
                }
                SelectControl {
                    id: RelayField::Evidence.id(&base),
                    label: t.get(Msg::EvidenceField).into_owned(),
                    options: evidence_options,
                    value: draft.evidence.clone(),
                    placeholder: t.get(Msg::NoEvidenceOption).into_owned(),
                    hint: evidence_hint,
                    error: error_of(t, &issues, RelayField::Evidence),
                    onchange: move |event: FormEvent| {
                        let value = event.value();
                        let citation = evidence_choice(&value, &listed, retained.as_ref());
                        onedit.call(RelayEdit::Evidence { value, citation });
                    },
                }
            }
            if draft.shows_relation() {
                SelectControl {
                    id: RelayField::Relation.id(&base),
                    label: t.get(Msg::RelationField { review: current }).into_owned(),
                    options: relation_options,
                    value: draft.relation.clone(),
                    placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                    error: error_of(t, &issues, RelayField::Relation),
                    onchange: text(RelayField::Relation),
                }
            }
            if draft.shows_reason() {
                InputControl {
                    id: RelayField::ReviewReason.id(&base),
                    label: t.get(Msg::ReviewReasonField).into_owned(),
                    multiline: true,
                    value: draft.reason.clone(),
                    error: error_of(t, &issues, RelayField::ReviewReason),
                    oninput: text(RelayField::ReviewReason),
                }
            }
            if draft.shows_changes() {
                ChangesGroup { base: base.clone(), candidates, marks: draft.marks.clone(), issues, review: true, unread, onedit }
            }
        }
    }
}

// ── The forms on the frame's state ─────────────────────────────────────────

/// The opening button and region of a form of the screen: with the read
/// (`landing`), [`FormDisclosure`] waits for the landing of a confirmed
/// record itself; without a read, the retained form is drawn as a
/// [`FormDisclosureView`] and the landing is waited for by the form drawn
/// once a read shows the screen (the retained form is gone by then).
#[component]
fn ScreenDisclosure(
    base: String,
    label: Msg,
    outcome: Msg,
    offered: bool,
    on_demand: Signal<OnDemand>,
    #[props(default)] blocked_reason: Option<Msg>,
    /// What opening the form focuses instead of its first field.
    #[props(default)]
    open_focus: Option<String>,
    landing: Option<Rc<ClientRelayWire>>,
    children: Element,
) -> Element {
    match landing {
        Some(data) => rsx! {
            FormDisclosure { base, label, outcome, offered, blocked_reason, open_focus, on_demand, data: relay_reads(data), {children} }
        },
        None => rsx! {
            FormDisclosureView { base, label, outcome, offered, blocked_reason, open_focus, on_demand, {children} }
        },
    }
}

/// "Add a question", a primary action of the screen (`data` is the read;
/// `None` draws the retained form of a screen without one).
#[component]
pub(crate) fn PoseDisclosure(
    topic_id: Uuid,
    data: Option<Rc<ClientRelayWire>>,
    reload_generation: u64,
) -> Element {
    let forms = use_context::<TopicFrameState>().client_relay_forms;
    let form = use_form(
        forms.pose,
        Uuid::nil(),
        topic_id,
        POSE_BASE.to_owned(),
        reload_generation,
    );
    let (draft, issues, status, busy) = form.shown(&());
    let on_demand = form.slot.on_demand;
    let outcome = forms.outcome(RelayFormKind::Pose, Uuid::nil());
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        ScreenDisclosure {
            base: POSE_BASE.to_owned(),
            label: Msg::AskOpen,
            outcome,
            offered: true,
            on_demand,
            landing: data,
            QuestionView {
                base: POSE_BASE.to_owned(),
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&(), edit),
                onsubmit: move |_| submitting.submit(&()),
            }
        }
    }
}

/// "Record an opinion", a primary action of the screen (`data` is the
/// read; `None` draws the retained form of a screen without one).
#[component]
pub(crate) fn OpinionDisclosure(
    topic_id: Uuid,
    data: Option<Rc<ClientRelayWire>>,
    reload_generation: u64,
) -> Element {
    let forms = use_context::<TopicFrameState>().client_relay_forms;
    let form = use_form(
        forms.opinion,
        Uuid::nil(),
        topic_id,
        OPINION_BASE.to_owned(),
        reload_generation,
    );
    let (draft, issues, status, busy) = form.shown(&());
    let on_demand = form.slot.on_demand;
    let outcome = forms.outcome(RelayFormKind::Opinion, Uuid::nil());
    let listed = listed_candidates(data.as_deref());
    let shown = listed.clone();
    let unread = data.is_none();
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        ScreenDisclosure {
            base: OPINION_BASE.to_owned(),
            label: Msg::OpinionOpen,
            outcome,
            offered: true,
            on_demand,
            landing: data,
            StatementView {
                base: OPINION_BASE.to_owned(),
                kind: StatementKind::Opinion,
                draft,
                candidates: listed,
                unread,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&(), edit),
                onsubmit: move |_| submit_statement(&submitting, &(), &shown),
            }
        }
    }
}

/// The records to mark as the read lists them (none without a read).
fn listed_candidates(data: Option<&ClientRelayWire>) -> Vec<Candidate> {
    data.map(|data| candidates(&data.context_targets))
        .unwrap_or_default()
}

/// The answer, relay and no-response forms at the end of a question: the
/// no response is offered at the relayed stage (and while a request of it
/// is unconfirmed); while one of the three is in flight or unconfirmed the
/// others say why and do not open.
#[component]
pub(crate) fn QuestionForms(
    topic_id: Uuid,
    data: Rc<ClientRelayWire>,
    question: ClientQuestionWire,
    reload_generation: u64,
) -> Element {
    let n = question.question;
    rsx! {
        AnswerForm { topic_id, data: Some(data.clone()), question: n, reload_generation }
        RelayForm { topic_id, question: n, reload_generation }
        NoResponseForm { topic_id, question: n, record: Some(question), reload_generation }
    }
}

/// The answer form of question `question`; `data` is the read (`None`
/// without one: no records to mark are listed).
#[component]
fn AnswerForm(
    topic_id: Uuid,
    data: Option<Rc<ClientRelayWire>>,
    question: u64,
    reload_generation: u64,
) -> Element {
    let forms = use_context::<TopicFrameState>().client_relay_forms;
    let key = number_key(question);
    let base = answer_base(question);
    let form = use_form(forms.answer, key, topic_id, base.clone(), reload_generation);
    let (draft, issues, status, busy) = form.shown(&question);
    let draft = StatementDraft {
        target: question,
        ..draft
    };
    let unsettled = form.slot.model.read().unsettled();
    let blocked = sibling_block(
        unsettled,
        forms.question_unsettled(question, RelayFormKind::Answer),
    );
    let on_demand = form.slot.on_demand;
    let open = blocked.is_none();
    let outcome = forms.outcome(RelayFormKind::Answer, key);
    let listed = listed_candidates(data.as_deref());
    let shown = listed.clone();
    let unread = data.is_none();
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        FormDisclosureView {
            base: base.clone(),
            label: Msg::AnswerOpen,
            outcome,
            offered: true,
            blocked_reason: blocked.clone(),
            on_demand,
            StatementView {
                base,
                kind: StatementKind::Answer,
                draft,
                candidates: listed,
                unread,
                issues,
                status,
                busy,
                blocked: blocked.is_some(),
                onedit: move |edit| editing.edit(&question, edit),
                onsubmit: move |_| if open { submit_statement(&submitting, &question, &shown) },
            }
        }
    }
}

#[component]
fn RelayForm(topic_id: Uuid, question: u64, reload_generation: u64) -> Element {
    let forms = use_context::<TopicFrameState>().client_relay_forms;
    let key = number_key(question);
    let base = relay_base(question);
    let form = use_form(forms.relay, key, topic_id, base.clone(), reload_generation);
    let (draft, issues, status, busy) = form.shown(&question);
    let draft = RelayDraft { question, ..draft };
    let unsettled = form.slot.model.read().unsettled();
    let blocked = sibling_block(
        unsettled,
        forms.question_unsettled(question, RelayFormKind::Relay),
    );
    let on_demand = form.slot.on_demand;
    let open = blocked.is_none();
    let outcome = forms.outcome(RelayFormKind::Relay, key);
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        FormDisclosureView {
            base: base.clone(),
            label: Msg::RelayOpen,
            outcome,
            offered: true,
            blocked_reason: blocked.clone(),
            on_demand,
            RelayView {
                base,
                draft,
                issues,
                status,
                busy,
                blocked: blocked.is_some(),
                onedit: move |edit| editing.edit(&question, edit),
                onsubmit: move |_| if open { submitting.submit(&question) },
            }
        }
    }
}

/// The no-response form of question `question`; `record` is the question
/// as read (`None` when the read does not show it: the draft names the
/// relay its retained request was pinned to).
#[component]
fn NoResponseForm(
    topic_id: Uuid,
    question: u64,
    record: Option<ClientQuestionWire>,
    reload_generation: u64,
) -> Element {
    let forms = use_context::<TopicFrameState>().client_relay_forms;
    let n = question;
    let key = number_key(n);
    let base = no_response_base(n);
    let form = use_form(
        forms.no_response,
        key,
        topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = record.as_ref().map_or_else(
        || NoResponseCtx {
            question: n,
            latest_relay: form.slot.model.read().draft.relay,
        },
        NoResponseCtx::of,
    );
    let (draft, issues, status, busy) = form.shown(&ctx);
    let draft = NoResponseDraft {
        question: n,
        ..draft
    };
    let relay = draft.relay_or(&ctx);
    let unsettled = form.slot.model.read().unsettled();
    let offered = action_offered(
        record
            .as_ref()
            .is_some_and(|question| question.status == ClientQuestionStatusWire::Relayed),
        &form.slot.model.read(),
    );
    let blocked = sibling_block(
        unsettled,
        forms.question_unsettled(n, RelayFormKind::NoResponse),
    );
    let on_demand = form.slot.on_demand;
    let open = blocked.is_none();
    let outcome = forms.outcome(RelayFormKind::NoResponse, key);
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        FormDisclosureView {
            base: base.clone(),
            label: Msg::NoResponseOpen,
            outcome,
            offered,
            blocked_reason: blocked.clone(),
            on_demand,
            NoResponseView {
                base,
                draft,
                relay,
                issues,
                status,
                busy,
                blocked: blocked.is_some(),
                onedit: move |edit| editing.edit(&ctx, edit),
                onsubmit: move |_| if open { submitting.submit(&ctx) },
            }
        }
    }
}

/// The correction and later-statement forms at the end of a statement: the
/// correction is the recorder's (a member the shell names otherwise sees
/// why), the later statement is offered while the statement is current (and
/// while a request of it is unconfirmed); while one is in flight or
/// unconfirmed the other says why and does not open.
#[component]
pub(crate) fn StatementForms(
    topic_id: Uuid,
    data: Rc<ClientRelayWire>,
    said: Statement,
    reload_generation: u64,
) -> Element {
    rsx! {
        CorrectForm { topic_id, statement: said.statement, said: Some(said.clone()), reload_generation }
        LaterForm { topic_id, data: Some(data), statement: said.statement, current: said.superseded_by.is_none(), reload_generation }
    }
}

/// The shell's signed-in handle, if it names one.
fn signed_in_handle() -> Option<String> {
    try_use_context::<Option<SignedInWire>>()
        .flatten()
        .and_then(|identity| identity.handle)
}

/// Why a correction cannot be opened by the shell's member: someone else
/// recorded the statement. Without a shell handle the server judges.
pub(crate) fn recorder_block(handle: Option<&str>, recorder: &str) -> Option<Msg> {
    handle
        .filter(|handle| *handle != recorder)
        .map(|_| Msg::ClientNotRecorder)
}

/// The correction form of statement `statement`; `said` is the statement
/// as read (`None` when the read does not show it: the draft keeps the
/// wording it started from, and the recorder is not named).
#[component]
fn CorrectForm(
    topic_id: Uuid,
    statement: u64,
    said: Option<Statement>,
    reload_generation: u64,
) -> Element {
    let forms = use_context::<TopicFrameState>().client_relay_forms;
    let s = statement;
    let key = number_key(s);
    let base = correct_base(s);
    let form = use_form(
        forms.correct,
        key,
        topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = said.as_ref().map_or_else(
        || CorrectCtx {
            statement: s,
            wording: form
                .slot
                .model
                .read()
                .draft
                .baseline
                .clone()
                .unwrap_or_else(|| ClientWordingWire {
                    version: 0,
                    quote: String::new(),
                    speaker: String::new(),
                    channel: ClientChannelWire::Other,
                    source_time_micros: 0,
                }),
        },
        CorrectCtx::of,
    );
    let (draft, issues, status, busy) = form.shown(&ctx);
    let unsettled = form.slot.model.read().unsettled();
    let handle = signed_in_handle();
    let recorder = said.map(|said| said.recorder);
    let blocked = if unsettled {
        None
    } else {
        recorder
            .as_deref()
            .and_then(|recorder| recorder_block(handle.as_deref(), recorder))
            .or_else(|| sibling_block(false, forms.statement_unsettled(s, RelayFormKind::Correct)))
    };
    let open = blocked.is_none();
    let on_demand = form.slot.on_demand;
    let outcome = forms.outcome(RelayFormKind::Correct, key);
    let (editing, submitting) = (form.clone(), form);
    let (editing_ctx, submitting_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosureView {
            base: base.clone(),
            label: Msg::CorrectOpen,
            outcome,
            offered: true,
            blocked_reason: blocked.clone(),
            on_demand,
            CorrectView {
                base,
                draft,
                recorder,
                issues,
                status,
                busy,
                blocked: blocked.is_some(),
                onedit: move |edit| editing.edit(&editing_ctx, edit),
                onsubmit: move |_| if open { submitting.submit(&submitting_ctx) },
            }
        }
    }
}

/// The later-statement form of statement `statement`, offered while it is
/// `current` (and while a request of it is unconfirmed); `data` is the
/// read (`None` without one: no records to mark are listed).
#[component]
fn LaterForm(
    topic_id: Uuid,
    data: Option<Rc<ClientRelayWire>>,
    statement: u64,
    current: bool,
    reload_generation: u64,
) -> Element {
    let forms = use_context::<TopicFrameState>().client_relay_forms;
    let key = number_key(statement);
    let base = later_base(statement);
    let form = use_form(forms.later, key, topic_id, base.clone(), reload_generation);
    let (draft, issues, status, busy) = form.shown(&statement);
    let draft = StatementDraft {
        target: statement,
        ..draft
    };
    let unsettled = form.slot.model.read().unsettled();
    let offered = action_offered(current, &form.slot.model.read());
    let blocked = sibling_block(
        unsettled,
        forms.statement_unsettled(statement, RelayFormKind::Later),
    );
    let on_demand = form.slot.on_demand;
    let open = blocked.is_none();
    let outcome = forms.outcome(RelayFormKind::Later, key);
    let listed = listed_candidates(data.as_deref());
    let shown = listed.clone();
    let unread = data.is_none();
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        FormDisclosureView {
            base: base.clone(),
            label: Msg::LaterOpen,
            outcome,
            offered,
            blocked_reason: blocked.clone(),
            on_demand,
            StatementView {
                base,
                kind: StatementKind::Later,
                draft,
                candidates: listed,
                unread,
                issues,
                status,
                busy,
                blocked: blocked.is_some(),
                onedit: move |edit| editing.edit(&statement, edit),
                onsubmit: move |_| if open { submit_statement(&submitting, &statement, &shown) },
            }
        }
    }
}

/// "Preview the result relay", the result review's action. Opening it
/// focuses the preview region and captures the official content the read
/// shows ([`open_preview`]): the region shows that content and the relay
/// form while the read still shows it, else only that the preview is no
/// longer valid and a way to close it, with the form itself while its
/// request is unconfirmed (the same submit sends the retained request,
/// whatever the read shows now); Escape in it closes it back to its opening
/// button. It stays offered without official content while its request is
/// unconfirmed; while a client response is in flight or unconfirmed it says
/// why and does not open. Without a read (`data` is `None`) only the
/// retained form is drawn, with no official content.
#[component]
pub(crate) fn ResultRelayForm(
    topic_id: Uuid,
    data: Option<Rc<ClientRelayWire>>,
    reload_generation: u64,
) -> Element {
    let forms = use_context::<TopicFrameState>().client_relay_forms;
    let form = use_form(
        forms.result,
        Uuid::nil(),
        topic_id,
        RESULT_BASE.to_owned(),
        reload_generation,
    );
    let official = data.as_ref().and_then(|data| data.official.clone());
    let current = official.as_ref().map(ResultCtx::of);
    let (draft, issues, status, busy) = form.shown(&current);
    let unsettled = form.slot.model.read().unsettled();
    let offered = action_offered(current.is_some(), &form.slot.model.read());
    let blocked = sibling_block(
        unsettled,
        forms.reviews_unsettled(&read_relays(data.as_deref())),
    );
    let mut on_demand = form.slot.on_demand;
    let open = on_demand.read().open;
    // Opening the form opens the preview (capturing what the read shows);
    // closing it closes the preview.
    use_effect(use_reactive!(|open, current| {
        let shown = forms.preview.peek().is_some();
        if open && !shown {
            open_preview(forms, current);
        } else if !open && shown {
            let mut preview = forms.preview;
            preview.set(None);
        }
    }));
    let shown = preview_shown((forms.preview)(), current);
    let valid = matches!(shown, Some(PreviewState::Open(_)));
    let sendable = blocked.is_none() && (valid || unsettled);
    let outcome = forms.outcome(RelayFormKind::ResultRelay, Uuid::nil());
    let described = valid && official.is_some();
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        ScreenDisclosure {
            base: RESULT_BASE.to_owned(),
            label: Msg::ResultPreviewOpen,
            outcome,
            offered,
            blocked_reason: blocked.clone(),
            open_focus: RESULT_PREVIEW.to_owned(),
            on_demand,
            landing: data,
            if let Some(state) = shown {
                ResultPreviewBody {
                    official,
                    state,
                    onclose: move |_| {
                        on_demand.write().closed();
                        crate::section_scroll::focus_element_when_settled(RESULT_TOGGLE);
                    },
                    if valid || unsettled {
                        ResultRelayView {
                            draft,
                            issues,
                            status,
                            busy,
                            blocked: blocked.is_some(),
                            described_by: described.then(|| PREVIEW_BOUNDARY.to_owned()),
                            onedit: move |edit| editing.edit(&current, edit),
                            onsubmit: move |_| if sendable { submitting.submit(&current) },
                        }
                    }
                }
            }
        }
    }
}

/// The client response form at the end of result relay `result_relay`:
/// the relay's current response is pinned at the first touch; while the
/// result relay is in flight or unconfirmed it says why and does not open.
/// `relayed` is the relay as read (`None` when the read does not show it:
/// the draft keeps the relay and response its retained request names);
/// `data` is the read (`None` without one: no records to mark and no
/// materials to cite are listed).
#[component]
pub(crate) fn ReviewForm(
    topic_id: Uuid,
    data: Option<Rc<ClientRelayWire>>,
    result_relay: u64,
    relayed: Option<ResultRelayWire>,
    reload_generation: u64,
) -> Element {
    let forms = use_context::<TopicFrameState>().client_relay_forms;
    let k = result_relay;
    let key = number_key(k);
    let base = review_base(k);
    let form = use_form(forms.review, key, topic_id, base.clone(), reload_generation);
    let ctx = relayed.as_ref().map_or_else(
        || {
            let model = form.slot.model.read();
            ReviewCtx {
                result_relay: k,
                relayed_on_micros: model.draft.relayed_on_micros,
                current: model.draft.current,
            }
        },
        ReviewCtx::of,
    );
    let binding = relayed
        .as_ref()
        .map_or(Msg::ReviewBindingRetained { relay: k }, review_binding);
    let (draft, issues, status, busy) = form.shown(&ctx);
    let (unsettled, retained) = {
        let model = form.slot.model.read();
        (model.unsettled(), retained_evidence(&model))
    };
    let blocked = sibling_block(unsettled, forms.result_unsettled());
    let open = blocked.is_none();
    let on_demand = form.slot.on_demand;
    let outcome = forms.outcome(RelayFormKind::Review, key);
    let listed = listed_candidates(data.as_deref());
    let shown = listed.clone();
    let evidence = data
        .as_ref()
        .map(|data| data.review_evidence_candidates.clone())
        .unwrap_or_default();
    let offered = evidence.clone();
    let unread = data.is_none();
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        FormDisclosureView {
            base: base.clone(),
            label: Msg::ReviewOpen,
            outcome,
            offered: true,
            blocked_reason: blocked.clone(),
            on_demand,
            ReviewView {
                base,
                draft,
                binding,
                candidates: listed,
                evidence,
                unread,
                unsettled,
                retained,
                issues,
                status,
                busy,
                blocked: blocked.is_some(),
                onedit: move |edit| editing.edit(&ctx, edit),
                onsubmit: move |_| if open { submit_review(&submitting, &ctx, &shown, &offered) },
            }
        }
    }
}

// ── The retained requests ──────────────────────────────────────────────────

/// The number a record's form-state key names (see [`number_key`]).
fn key_number(key: Uuid) -> u64 {
    u64::try_from(key.as_u128()).unwrap_or(u64::MAX)
}

/// The questions the read shows (none without one).
fn read_questions(data: Option<&ClientRelayWire>) -> Vec<u64> {
    data.map(|data| {
        data.questions
            .iter()
            .map(|question| question.question)
            .collect()
    })
    .unwrap_or_default()
}

/// The statements the read shows, answers then opinions (none without one).
fn read_statements(data: Option<&ClientRelayWire>) -> Vec<u64> {
    data.map(|data| {
        data.questions
            .iter()
            .flat_map(|question| question.answers.iter().map(|said| said.statement))
            .chain(data.opinions.iter().map(|said| said.statement))
            .collect()
    })
    .unwrap_or_default()
}

/// The result relays the read shows (none without one).
fn read_relays(data: Option<&ClientRelayWire>) -> Vec<u64> {
    data.map(|data| {
        data.result_relays
            .iter()
            .map(|relayed| relayed.result_relay)
            .collect()
    })
    .unwrap_or_default()
}

/// The records whose form of `store` holds a request in flight or
/// unconfirmed while `shown` (the records the read shows) does not hold
/// them, by number.
fn retained_records<S: FormSpec>(store: FormStore<S>, shown: &[u64]) -> Vec<u64> {
    let mut numbers: Vec<u64> = store
        .unsettled()
        .into_iter()
        .map(|(key, _)| key_number(key))
        .filter(|number| !shown.contains(number))
        .collect();
    numbers.sort_unstable();
    numbers
}

/// The reload generation a retained form observes: the read's, else the
/// one it last saw (no read again is made up without a read).
fn held_generation<S: FormSpec>(store: FormStore<S>, key: Uuid, read: Option<u64>) -> u64 {
    read.unwrap_or_else(|| {
        store
            .slot(key)
            .model
            .peek()
            .applied_reload
            .unwrap_or_default()
    })
}

/// The forms whose request is in flight or unconfirmed but whose place the
/// screen does not draw: a record the read (`data`) does not show, or,
/// without a read, every such form (the question, the opinion and the
/// result relay too). Absence is no confirmation: each keeps its status
/// line and the same submit sends the retained request, and nothing of the
/// records is drawn (only their numbers). `reload` is the read's reload
/// generation. A form whose record the read shows is drawn in the record
/// alone.
#[component]
pub(crate) fn RetainedRelayForms(
    topic_id: Uuid,
    data: Option<Rc<ClientRelayWire>>,
    reload: Option<u64>,
) -> Element {
    let t = use_text();
    let forms = use_context::<TopicFrameState>().client_relay_forms;
    let read = data.as_deref();
    let unread = read.is_none();
    let pose = unread && !forms.pose.unsettled().is_empty();
    let opinion = unread && !forms.opinion.unsettled().is_empty();
    let result = unread && !forms.result.unsettled().is_empty();
    let (questions, statements, relays) = (
        read_questions(read),
        read_statements(read),
        read_relays(read),
    );
    let answers = retained_records(forms.answer, &questions);
    let relayed = retained_records(forms.relay, &questions);
    let no_responses = retained_records(forms.no_response, &questions);
    let corrections = retained_records(forms.correct, &statements);
    let later = retained_records(forms.later, &statements);
    let reviews = retained_records(forms.review, &relays);
    let any = pose
        || opinion
        || result
        || [
            &answers,
            &relayed,
            &no_responses,
            &corrections,
            &later,
            &reviews,
        ]
        .iter()
        .any(|numbers| !numbers.is_empty());
    if !any {
        return rsx! {};
    }
    let nil = Uuid::nil();
    rsx! {
        section { id: "client-relay-retained", class: "section stack", "aria-labelledby": "client-relay-retained-heading",
            h3 { id: "client-relay-retained-heading", class: "type-heading", "{t.get(Msg::RetainedRequestsHeading)}" }
            p { id: "client-relay-retained-help", "{t.get(Msg::RetainedRequestsHelp)}" }
            if pose {
                PoseDisclosure { topic_id, data: None, reload_generation: held_generation(forms.pose, nil, reload) }
            }
            if opinion {
                OpinionDisclosure { topic_id, data: None, reload_generation: held_generation(forms.opinion, nil, reload) }
            }
            for n in answers {
                AnswerForm { key: "answer-{n}", topic_id, data: data.clone(), question: n, reload_generation: held_generation(forms.answer, number_key(n), reload) }
            }
            for n in relayed {
                RelayForm { key: "relay-{n}", topic_id, question: n, reload_generation: held_generation(forms.relay, number_key(n), reload) }
            }
            for n in no_responses {
                NoResponseForm { key: "no-response-{n}", topic_id, question: n, record: None, reload_generation: held_generation(forms.no_response, number_key(n), reload) }
            }
            for s in corrections {
                CorrectForm { key: "correct-{s}", topic_id, statement: s, said: None, reload_generation: held_generation(forms.correct, number_key(s), reload) }
            }
            for s in later {
                LaterForm { key: "later-{s}", topic_id, data: data.clone(), statement: s, current: false, reload_generation: held_generation(forms.later, number_key(s), reload) }
            }
            if result {
                ResultRelayForm { topic_id, data: None, reload_generation: held_generation(forms.result, nil, reload) }
            }
            for k in reviews {
                ReviewForm { key: "review-{k}", topic_id, data: data.clone(), result_relay: k, relayed: None, reload_generation: held_generation(forms.review, number_key(k), reload) }
            }
        }
    }
}

// ── The screen's landings ──────────────────────────────────────────────────

/// The records a form of which waits outside the read: seen with a request
/// in flight or unconfirmed, kept while that lasts, its landing waits or its
/// success sentence is said.
#[derive(Default)]
struct HeldLandings {
    questions: BTreeSet<u64>,
    statements: BTreeSet<u64>,
    relays: BTreeSet<u64>,
}

/// Whether a form's request or landing still waits, or its success sentence
/// is said: the focus may land before the read that shows the record again,
/// and dropping the wait then would end the sentence before it is drawn.
fn waits<S: FormSpec>(store: FormStore<S>, number: u64) -> bool {
    let slot = store.slot(number_key(number));
    if slot.model.read().unsettled() {
        return true;
    }
    let on_demand = slot.on_demand.read();
    on_demand.recorded || on_demand.focus_pending.is_some()
}

/// `held` kept to the records that still wait (`waiting`), with the ones
/// `retained` names added; then those `shown` does not hold, appended to it.
fn with_held(
    shown: Vec<u64>,
    held: &mut BTreeSet<u64>,
    retained: impl IntoIterator<Item = u64>,
    waiting: impl Fn(u64) -> bool,
) -> Vec<u64> {
    held.extend(retained);
    held.retain(|number| waiting(*number));
    let extra: Vec<u64> = held
        .iter()
        .copied()
        .filter(|number| !shown.contains(number))
        .collect();
    shown.into_iter().chain(extra).collect()
}

/// The focus that follows a confirmed answer, relay, no response,
/// correction, later statement or client response, waited for by the
/// client relay screen itself: those forms are drawn inside their records,
/// which a read replaces (a superseded statement loses its later-statement
/// form, a question past the relayed stage its no-response form), so the
/// wait must not end with the form. It ends when the record is shown and
/// focused, or when the screen is left. A record the read (`data`) does
/// not show, or a screen without a read, keeps the wait of a form whose
/// request is in flight or unconfirmed (drawn in the retained requests)
/// until its landing is done and its success sentence is no longer said.
#[component]
pub(crate) fn RelayLandings(data: Option<Rc<ClientRelayWire>>) -> Element {
    let forms = use_context::<TopicFrameState>().client_relay_forms;
    let read = data.as_deref();
    let held = use_hook(|| Rc::new(RefCell::new(HeldLandings::default())));
    let (questions, statements, relays) = {
        let mut held = held.borrow_mut();
        let questions = with_held(
            read_questions(read),
            &mut held.questions,
            [
                retained_records(forms.answer, &[]),
                retained_records(forms.relay, &[]),
                retained_records(forms.no_response, &[]),
            ]
            .concat(),
            |n| waits(forms.answer, n) || waits(forms.relay, n) || waits(forms.no_response, n),
        );
        let statements = with_held(
            read_statements(read),
            &mut held.statements,
            [
                retained_records(forms.correct, &[]),
                retained_records(forms.later, &[]),
            ]
            .concat(),
            |s| waits(forms.correct, s) || waits(forms.later, s),
        );
        let relays = with_held(
            read_relays(read),
            &mut held.relays,
            retained_records(forms.review, &[]),
            |k| waits(forms.review, k),
        );
        (questions, statements, relays)
    };
    rsx! {
        for n in questions {
            QuestionLandings {
                key: "question-{n}",
                answer: forms.answer.slot(number_key(n)).on_demand,
                relay: forms.relay.slot(number_key(n)).on_demand,
                no_response: forms.no_response.slot(number_key(n)).on_demand,
                data: data.clone(),
            }
        }
        for s in statements {
            StatementLandings {
                key: "statement-{s}",
                correct: forms.correct.slot(number_key(s)).on_demand,
                later: forms.later.slot(number_key(s)).on_demand,
                data: data.clone(),
            }
        }
        for k in relays {
            ReviewLandings {
                key: "review-{k}",
                review: forms.review.slot(number_key(k)).on_demand,
                data: data.clone(),
            }
        }
    }
}

/// The waits of one question's answer, relay and no-response landings (see
/// [`RelayLandings`]); it draws nothing.
#[component]
fn QuestionLandings(
    answer: Signal<OnDemand>,
    relay: Signal<OnDemand>,
    no_response: Signal<OnDemand>,
    data: Option<Rc<ClientRelayWire>>,
) -> Element {
    let _answer = use_landing(answer, relay_reads_of(data.clone()));
    let _relay = use_landing(relay, relay_reads_of(data.clone()));
    let _no_response = use_landing(no_response, relay_reads_of(data));
    rsx! {}
}

/// The waits of one statement's correction and later-statement landings
/// (see [`RelayLandings`]); it draws nothing.
#[component]
fn StatementLandings(
    correct: Signal<OnDemand>,
    later: Signal<OnDemand>,
    data: Option<Rc<ClientRelayWire>>,
) -> Element {
    let _correct = use_landing(correct, relay_reads_of(data.clone()));
    let _later = use_landing(later, relay_reads_of(data));
    rsx! {}
}

/// The wait of one result relay's client response landing (see
/// [`RelayLandings`]); it draws nothing.
#[component]
fn ReviewLandings(review: Signal<OnDemand>, data: Option<Rc<ClientRelayWire>>) -> Element {
    let _review = use_landing(review, relay_reads_of(data));
    rsx! {}
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests;
