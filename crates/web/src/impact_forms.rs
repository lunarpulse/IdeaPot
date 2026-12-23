// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The forms of the impact area (S-09) on the shared form behaviour: a
//! participation objection and the judgment of one; an execution's
//! registration, its progress and completion notes and a judgment on it;
//! and the decision area's confirmation that a reconsideration needs no
//! change. Every problem the input
//! alone decides is shown at once in field order with the server's sentence,
//! the first one takes the focus and nothing is sent. The drafts, problems,
//! status lines, retained requests and open forms are the topic frame's
//! ([`ImpactForms`]): they outlive a move between the topic's screens, the
//! frame sends the requests and sees an explicit read again, and a coded
//! refusal of the topic clears them all.
//!
//! A judgment is drafted against the objection's version its first touch
//! pins (an execution's form: the execution's version, and for a judgment the
//! judgments it allowed; a registration: the official version; a no-change
//! confirmation: the topic version); a later read never re-bases it, and a
//! draft the server refuses as a conflict is discarded only by an explicit
//! read again. Only sending the same input again confirms an unknown
//! outcome, and a form stays offered while its outcome is unconfirmed, even
//! once the read shows the objection open or decided, the judgment holding
//! or the reconsideration closed.
//!
//! The success sentence of a confirmed command depends on what the server
//! answered: the frame keeps the last receipt of each form
//! ([`ImpactForms::receipts`]) and [`impact_outcome`] tells it.

use std::collections::BTreeMap;
use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::{ConfirmNoChangeNeededWire, NoChangeResultWire, ReconsiderationWire};
use ideapot_wire::execution::{
    ExecutionJudgmentWire, ExecutionResultWire, ExecutionWire, ExecutionsWire,
    RecordExecutionProgressWire, RegisterExecutionWire, ReversibilityWire,
    StateExecutionJudgmentWire,
};
use ideapot_wire::impact::ImpactReviewWire;
use ideapot_wire::scope_objection::*;

use crate::command::Command;
use crate::controls::{ChoiceGroup, InputControl, RadioOption, SelectControl};
use crate::refusal::Rejection;

use crate::execution_records::{
    judgment_value as execution_judgment_value, kind, refuses_progress,
};
use crate::form::{
    action_offered, number_key, use_form, use_form_store_with, FormDisclosure, FormRequest,
    FormShell, FormSpec, FormStatus, FormStore, Issue, Issues, Landing, LandingReads,
};
use crate::i18n::{use_text, Msg, Text};
use crate::participation_scope::{is_open, judgment_text, judgment_value};

use crate::topic_frame::{AgreementSnapshot, ImpactSnapshot, PanelRead, TopicFrameState};
use crate::workbench::server_field_name;

/// The server's limit for the impact, every reason, note and the risk and
/// conditions, in characters.
const MAX_CHARS: usize = 1000;
/// The server's limits of an execution's name, description and review
/// condition, in characters.
const NAME_CHARS: usize = 120;
const DESCRIPTION_CHARS: usize = 2000;
const REVIEW_CHARS: usize = 500;

/// The landing reads of a form of the impact area: the impact read, and the
/// executions read once it answered.
pub(crate) fn impact_reads(
    impact: Rc<ImpactReviewWire>,
    executions: Option<Rc<ExecutionsWire>>,
) -> LandingReads {
    LandingReads {
        workbench: None,
        understanding: None,
        agreement: None,
        session: None,
        sent: None,
        incoming: None,
        concepts: None,
        impact: Some(impact),
        executions,
        artifacts: None,
        handoff: None,
        client_relay: None,
        sharing_policy: None,
        notifications: None,
    }
}

/// The landing reads of an execution's form: the executions read it lands in
/// (and the impact read, once it answered).
pub(crate) fn execution_reads(
    impact: Option<Rc<ImpactReviewWire>>,
    executions: Rc<ExecutionsWire>,
) -> LandingReads {
    LandingReads {
        workbench: None,
        understanding: None,
        agreement: None,
        session: None,
        sent: None,
        incoming: None,
        concepts: None,
        impact,
        executions: Some(executions),
        artifacts: None,
        handoff: None,
        client_relay: None,
        sharing_policy: None,
        notifications: None,
    }
}

/// The problem of a text, in the server's order: the trimmed text is empty,
/// holds a control character (a `block` keeps its line breaks), or is longer
/// than `max` characters. `wording` is the empty, control and too long
/// sentence.
fn text_issue(raw: &str, max: usize, block: bool, wording: [Msg; 3]) -> Option<Msg> {
    let [empty, control, long] = wording;
    let text = raw.trim();
    if text.is_empty() {
        Some(empty)
    } else if text
        .chars()
        .any(|character| character.is_control() && !(block && character == '\n'))
    {
        Some(control)
    } else if text.chars().count() > max {
        Some(long)
    } else {
        None
    }
}

/// [`text_issue`] of a multi-line text of at most [`MAX_CHARS`].
fn block_issue(raw: &str, wording: [Msg; 3]) -> Option<Msg> {
    text_issue(raw, MAX_CHARS, true, wording)
}

/// Every problem found, in field order, none stopping the others.
fn issues_of<F: Copy + Ord>(problems: impl IntoIterator<Item = (F, Option<Msg>)>) -> Issues<F> {
    Issues::new(
        problems
            .into_iter()
            .filter_map(|(field, problem)| problem.map(|message| Issue { field, message }))
            .collect(),
    )
}

// ── The requests ───────────────────────────────────────────────────────────

impl Command for RaiseScopeObjectionWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for RaiseScopeObjectionWire {
    type Receipt = ScopeObjectionResultWire;

    async fn send(self) -> Result<ScopeObjectionResultWire, ServerFnError> {
        crate::scope_objection::raise_scope_objection(self).await
    }

    fn landing(&self, receipt: &ScopeObjectionResultWire) -> Option<Landing> {
        Some(Landing::ScopeObjection {
            objection: receipt.objection,
            version: receipt.version,
        })
    }
}

impl Command for JudgeScopeObjectionWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for JudgeScopeObjectionWire {
    type Receipt = ScopeObjectionResultWire;

    async fn send(self) -> Result<ScopeObjectionResultWire, ServerFnError> {
        crate::scope_objection::judge_scope_objection(self).await
    }

    fn landing(&self, receipt: &ScopeObjectionResultWire) -> Option<Landing> {
        Some(Landing::ScopeObjection {
            objection: receipt.objection,
            version: receipt.version,
        })
    }
}

impl Command for RegisterExecutionWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for RegisterExecutionWire {
    type Receipt = ExecutionResultWire;

    async fn send(self) -> Result<ExecutionResultWire, ServerFnError> {
        crate::execution::register_execution(self).await
    }

    fn landing(&self, receipt: &ExecutionResultWire) -> Option<Landing> {
        Some(Landing::Execution {
            number: receipt.number,
            version: receipt.version,
        })
    }
}

impl Command for RecordExecutionProgressWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for RecordExecutionProgressWire {
    type Receipt = ExecutionResultWire;

    async fn send(self) -> Result<ExecutionResultWire, ServerFnError> {
        crate::execution::record_execution_progress(self).await
    }

    fn landing(&self, receipt: &ExecutionResultWire) -> Option<Landing> {
        Some(Landing::Execution {
            number: receipt.number,
            version: receipt.version,
        })
    }
}

impl Command for StateExecutionJudgmentWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for StateExecutionJudgmentWire {
    type Receipt = ExecutionResultWire;

    async fn send(self) -> Result<ExecutionResultWire, ServerFnError> {
        crate::execution::state_execution_judgment(self).await
    }

    fn landing(&self, receipt: &ExecutionResultWire) -> Option<Landing> {
        Some(Landing::Execution {
            number: receipt.number,
            version: receipt.version,
        })
    }
}

impl Command for ConfirmNoChangeNeededWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for ConfirmNoChangeNeededWire {
    type Receipt = NoChangeResultWire;

    async fn send(self) -> Result<NoChangeResultWire, ServerFnError> {
        // The tests hold the answer back to see who settles it.
        #[cfg(all(test, feature = "server"))]
        {
            if let Some(answer) = tests::held_no_change_answer() {
                return answer.await;
            }
        }
        crate::reconsideration::confirm_no_change_needed(self).await
    }

    /// The open reconsideration's section while it stays open, its closed
    /// line once this confirmation closed it.
    fn landing(&self, receipt: &NoChangeResultWire) -> Option<Landing> {
        Some(Landing::NoChange {
            reconsideration: receipt.reconsideration,
        })
    }
}

// ── A participation objection ──────────────────────────────────────────────

/// The fields of an objection; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RaiseField {
    Impact,
    Reason,
}

impl RaiseField {
    /// The field the server table names `name` (its English label).
    fn of_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::SCOPE_OBJECTION_IMPACT => Some(Self::Impact),
            crate::machine_text::SCOPE_OBJECTION_REASON => Some(Self::Reason),
            _ => None,
        }
    }

    pub(crate) fn id(self, base: &str) -> String {
        match self {
            Self::Impact => format!("{base}-impact"),
            Self::Reason => format!("{base}-reason"),
        }
    }
}

/// What the member typed: how the decision affects them and why they should
/// take part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RaiseDraft {
    pub(crate) impact: String,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RaiseEdit {
    Impact(String),
    Reason(String),
}

/// A participation objection of a topic member who is not a related member.
/// It has no version to draft against: the request is fixed by its input.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RaiseObjectionSpec;

impl FormSpec for RaiseObjectionSpec {
    type Draft = RaiseDraft;
    type Field = RaiseField;
    type Edit = RaiseEdit;
    type Ctx = ();
    type Request = RaiseScopeObjectionWire;
    const FOLLOWS_READ: bool = false;

    fn initial(_: &()) -> RaiseDraft {
        RaiseDraft::default()
    }

    fn apply(draft: &mut RaiseDraft, edit: RaiseEdit) -> RaiseField {
        match edit {
            RaiseEdit::Impact(text) => {
                draft.impact = text;
                RaiseField::Impact
            }
            RaiseEdit::Reason(text) => {
                draft.reason = text;
                RaiseField::Reason
            }
        }
    }

    fn validate(draft: &RaiseDraft) -> Issues<RaiseField> {
        issues_of([
            (
                RaiseField::Impact,
                block_issue(
                    &draft.impact,
                    [
                        Msg::ScopeImpactRequired,
                        Msg::ScopeImpactControl,
                        Msg::ScopeImpactTooLong,
                    ],
                ),
            ),
            (
                RaiseField::Reason,
                block_issue(
                    &draft.reason,
                    [
                        Msg::ScopeReasonRequired,
                        Msg::ReasonControl,
                        Msg::ReasonTooLong,
                    ],
                ),
            ),
        ])
    }

    fn revalidates(_: RaiseField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &RaiseDraft) -> RaiseScopeObjectionWire {
        RaiseScopeObjectionWire {
            command_id: Uuid::nil(),
            topic_id,
            impact: draft.impact.trim().to_owned(),
            reason: draft.reason.trim().to_owned(),
        }
    }

    fn field_id(field: RaiseField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<RaiseField> {
        server_field_name(refusal, |name| RaiseField::of_name(name).is_some())
            .and_then(RaiseField::of_name)
    }
}

// ── The judgment of an objection ───────────────────────────────────────────

/// The fields of a judgment; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum JudgeField {
    Judgment,
    Reason,
}

impl JudgeField {
    /// The field the server table names `name`.
    fn of_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::SCOPE_OBJECTION_JUDGMENT => Some(Self::Judgment),
            crate::machine_text::SCOPE_OBJECTION_JUDGE_REASON => Some(Self::Reason),
            _ => None,
        }
    }

    pub(crate) fn id(self, base: &str) -> String {
        match self {
            Self::Judgment => format!("{base}-judgment"),
            Self::Reason => format!("{base}-reason"),
        }
    }
}

/// A judgment's draft: the objection and the version it is drafted against
/// (pinned by the first touch), the judgment (none until chosen) and the
/// reason.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct JudgeDraft {
    pub(crate) objection: u64,
    pub(crate) version: u64,
    pub(crate) judgment: Option<ScopeJudgmentWire>,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum JudgeEdit {
    Judgment(ScopeJudgmentWire),
    Reason(String),
}

/// What a judgment reads at each touch: the objection and its current
/// version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct JudgeCtx {
    pub(crate) objection: u64,
    pub(crate) version: u64,
}

/// What the request of a draft without a judgment would carry. The form
/// model never builds one (a request is made only of a draft that passes the
/// rules, also to compare it with one whose outcome is unknown), and a chosen
/// radio cannot be unchosen, so no judgment is ever sent that was not chosen.
const NO_JUDGMENT: ScopeJudgmentWire = ScopeJudgmentWire::Reject;

/// A required party's judgment of an open objection, drafted against the
/// objection's version the first touch pins.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct JudgeObjectionSpec;

impl FormSpec for JudgeObjectionSpec {
    type Draft = JudgeDraft;
    type Field = JudgeField;
    type Edit = JudgeEdit;
    type Ctx = JudgeCtx;
    type Request = JudgeScopeObjectionWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &JudgeCtx) -> JudgeDraft {
        JudgeDraft {
            objection: ctx.objection,
            version: ctx.version,
            ..JudgeDraft::default()
        }
    }

    fn apply(draft: &mut JudgeDraft, edit: JudgeEdit) -> JudgeField {
        match edit {
            JudgeEdit::Judgment(judgment) => {
                draft.judgment = Some(judgment);
                JudgeField::Judgment
            }
            JudgeEdit::Reason(text) => {
                draft.reason = text;
                JudgeField::Reason
            }
        }
    }

    fn validate(draft: &JudgeDraft) -> Issues<JudgeField> {
        issues_of([
            (
                JudgeField::Judgment,
                draft.judgment.is_none().then_some(Msg::ScopeChooseJudgment),
            ),
            (
                JudgeField::Reason,
                block_issue(
                    &draft.reason,
                    [
                        Msg::JudgmentReasonRequired,
                        Msg::ReasonControl,
                        Msg::ReasonTooLong,
                    ],
                ),
            ),
        ])
    }

    fn revalidates(_: JudgeField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &JudgeDraft) -> JudgeScopeObjectionWire {
        JudgeScopeObjectionWire {
            command_id: Uuid::nil(),
            topic_id,
            objection: draft.objection,
            version: draft.version,
            judgment: draft.judgment.unwrap_or(NO_JUDGMENT),
            reason: draft.reason.trim().to_owned(),
        }
    }

    fn field_id(field: JudgeField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<JudgeField> {
        server_field_name(refusal, |name| JudgeField::of_name(name).is_some())
            .and_then(JudgeField::of_name)
    }
}

// ── An execution's registration ────────────────────────────────────────────

/// The fields of a registration; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RegisterField {
    Name,
    Description,
    Assignee,
    Reversibility,
}

impl RegisterField {
    /// The field the server table names `name`.
    fn of_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::EXECUTION_NAME => Some(Self::Name),
            crate::machine_text::EXECUTION_DESCRIPTION => Some(Self::Description),
            crate::machine_text::EXECUTION_ASSIGNEE => Some(Self::Assignee),
            crate::machine_text::EXECUTION_REVERSIBILITY => Some(Self::Reversibility),
            _ => None,
        }
    }

    pub(crate) fn id(self, base: &str) -> String {
        match self {
            Self::Name => format!("{base}-name"),
            Self::Description => format!("{base}-description"),
            Self::Assignee => format!("{base}-assignee"),
            Self::Reversibility => format!("{base}-reversibility"),
        }
    }
}

/// The choice value of a reversibility; the same snake_case string as on
/// the wire.
pub(crate) fn reversibility_value(reversibility: ReversibilityWire) -> &'static str {
    match reversibility {
        ReversibilityWire::Reversible => "reversible",
        ReversibilityWire::Irreversible => "irreversible",
        ReversibilityWire::Unclassified => "unclassified",
    }
}

/// The reversibility a choice value names; none for the empty choice.
fn reversibility_of(value: &str) -> Option<ReversibilityWire> {
    [
        ReversibilityWire::Reversible,
        ReversibilityWire::Irreversible,
        ReversibilityWire::Unclassified,
    ]
    .into_iter()
    .find(|reversibility| reversibility_value(*reversibility) == value)
}

/// A registration's draft: the official version it links to (pinned by the
/// first touch), the name, the description, the assignee's handle and the
/// reversibility (none until chosen).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RegisterDraft {
    pub(crate) official_version: u64,
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) assignee: String,
    pub(crate) reversibility: Option<ReversibilityWire>,
}

/// An edit of a registration; the two choices carry the chosen value (empty:
/// the choice was cleared).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RegisterEdit {
    Name(String),
    Description(String),
    Assignee(String),
    Reversibility(String),
}

/// What a registration reads at each touch: the current official version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RegisterCtx {
    pub(crate) official_version: u64,
}

/// What the request of a draft without a reversibility would carry. The form
/// model never builds one (a request is made only of a draft that passes the
/// rules, also to compare it with one whose outcome is unknown, and a cleared
/// choice fails them), so no reversibility is ever sent that was not chosen.
const NO_REVERSIBILITY: ReversibilityWire = ReversibilityWire::Unclassified;

/// A related member's registration of an execution, linked to the official
/// version the first touch pins.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RegisterExecutionSpec;

impl FormSpec for RegisterExecutionSpec {
    type Draft = RegisterDraft;
    type Field = RegisterField;
    type Edit = RegisterEdit;
    type Ctx = RegisterCtx;
    type Request = RegisterExecutionWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &RegisterCtx) -> RegisterDraft {
        RegisterDraft {
            official_version: ctx.official_version,
            ..RegisterDraft::default()
        }
    }

    fn apply(draft: &mut RegisterDraft, edit: RegisterEdit) -> RegisterField {
        match edit {
            RegisterEdit::Name(text) => {
                draft.name = text;
                RegisterField::Name
            }
            RegisterEdit::Description(text) => {
                draft.description = text;
                RegisterField::Description
            }
            RegisterEdit::Assignee(handle) => {
                draft.assignee = handle;
                RegisterField::Assignee
            }
            RegisterEdit::Reversibility(value) => {
                draft.reversibility = reversibility_of(&value);
                RegisterField::Reversibility
            }
        }
    }

    fn validate(draft: &RegisterDraft) -> Issues<RegisterField> {
        issues_of([
            (
                RegisterField::Name,
                text_issue(
                    &draft.name,
                    NAME_CHARS,
                    false,
                    [
                        Msg::ExecutionNameRequired,
                        Msg::ExecutionNameOneLine,
                        Msg::ExecutionNameTooLong,
                    ],
                ),
            ),
            (
                RegisterField::Description,
                text_issue(
                    &draft.description,
                    DESCRIPTION_CHARS,
                    true,
                    [
                        Msg::ExecutionDescriptionRequired,
                        Msg::ExecutionDescriptionControl,
                        Msg::ExecutionDescriptionTooLong,
                    ],
                ),
            ),
            (
                RegisterField::Assignee,
                draft
                    .assignee
                    .trim()
                    .is_empty()
                    .then_some(Msg::AssigneeRequired),
            ),
            (
                RegisterField::Reversibility,
                draft
                    .reversibility
                    .is_none()
                    .then_some(Msg::ReversibilityRequired),
            ),
        ])
    }

    fn revalidates(_: RegisterField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &RegisterDraft) -> RegisterExecutionWire {
        RegisterExecutionWire {
            command_id: Uuid::nil(),
            topic_id,
            official_version: draft.official_version,
            name: draft.name.trim().to_owned(),
            description: draft.description.trim().to_owned(),
            assignee: draft.assignee.trim().to_owned(),
            reversibility: draft.reversibility.unwrap_or(NO_REVERSIBILITY),
        }
    }

    fn field_id(field: RegisterField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<RegisterField> {
        server_field_name(refusal, |name| RegisterField::of_name(name).is_some())
            .and_then(RegisterField::of_name)
    }
}

// ── An execution's progress and completion ─────────────────────────────────

/// The one field of a progress or completion note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ProgressField {
    Note,
}

/// A note's draft: the execution and the version it is drafted against
/// (pinned by the first touch), whether it records the completion, and the
/// note.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProgressDraft {
    pub(crate) number: u64,
    pub(crate) version: u64,
    pub(crate) completes: bool,
    pub(crate) note: String,
}

/// What a note reads at each touch: the execution, its current version and
/// which of the two notes the form records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProgressCtx {
    pub(crate) number: u64,
    pub(crate) version: u64,
    pub(crate) completes: bool,
}

/// The key of an execution's progress form (`completes = false`) or
/// completion form in the one store of both: the two never share one.
pub(crate) fn progress_key(number: u64, completes: bool) -> Uuid {
    number_key(number.saturating_mul(2) + u64::from(completes))
}

/// Whether `key` is a completion form's (see [`progress_key`]).
fn completes_key(key: Uuid) -> bool {
    key.as_u128() % 2 == 1
}

/// The field name of the note a draft records.
fn note_name(completes: bool) -> &'static str {
    if completes {
        crate::machine_text::EXECUTION_COMPLETION_NOTE
    } else {
        crate::machine_text::EXECUTION_PROGRESS_NOTE
    }
}

/// A progress or completion note on an execution, drafted against the
/// execution's version the first touch pins.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProgressSpec;

impl FormSpec for ProgressSpec {
    type Draft = ProgressDraft;
    type Field = ProgressField;
    type Edit = String;
    type Ctx = ProgressCtx;
    type Request = RecordExecutionProgressWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &ProgressCtx) -> ProgressDraft {
        ProgressDraft {
            number: ctx.number,
            version: ctx.version,
            completes: ctx.completes,
            note: String::new(),
        }
    }

    fn apply(draft: &mut ProgressDraft, note: String) -> ProgressField {
        draft.note = note;
        ProgressField::Note
    }

    fn validate(draft: &ProgressDraft) -> Issues<ProgressField> {
        let empty = if draft.completes {
            Msg::CompletionNoteRequired
        } else {
            Msg::ProgressNoteRequired
        };
        issues_of([(
            ProgressField::Note,
            block_issue(&draft.note, [empty, Msg::NoteControl, Msg::NoteTooLong]),
        )])
    }

    fn revalidates(_: ProgressField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &ProgressDraft) -> RecordExecutionProgressWire {
        RecordExecutionProgressWire {
            command_id: Uuid::nil(),
            topic_id,
            number: draft.number,
            version: draft.version,
            note: draft.note.trim().to_owned(),
            completes: draft.completes,
        }
    }

    fn field_id(_: ProgressField, base: &str) -> String {
        format!("{base}-note")
    }

    /// The note of either form.
    fn server_field(refusal: Rejection) -> Option<ProgressField> {
        server_field_name(refusal, |name| {
            name == crate::machine_text::EXECUTION_PROGRESS_NOTE
                || name == crate::machine_text::EXECUTION_COMPLETION_NOTE
        })
        .map(|_| ProgressField::Note)
    }

    /// The note this draft records: a completion's sentence is never tied to
    /// a progress note, nor the other way round.
    fn server_field_in(draft: &ProgressDraft, refusal: Rejection) -> Option<ProgressField> {
        let drawn = note_name(draft.completes);
        server_field_name(refusal, |name| name == drawn).map(|_| ProgressField::Note)
    }
}

// ── A judgment on an execution ─────────────────────────────────────────────

/// The fields of a judgment on an execution; the declaration order is the
/// screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum JudgmentField {
    Judgment,
    Reason,
    Conditions,
    ReviewCondition,
}

impl JudgmentField {
    /// The field the server table names `name`.
    fn of_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::EXECUTION_JUDGMENT => Some(Self::Judgment),
            crate::machine_text::EXECUTION_REASON => Some(Self::Reason),
            crate::machine_text::EXECUTION_CONDITIONS => Some(Self::Conditions),
            crate::machine_text::EXECUTION_REVIEW_CONDITION => Some(Self::ReviewCondition),
            _ => None,
        }
    }

    pub(crate) fn id(self, base: &str) -> String {
        match self {
            Self::Judgment => format!("{base}-judgment"),
            Self::Reason => format!("{base}-reason"),
            Self::Conditions => format!("{base}-conditions"),
            Self::ReviewCondition => format!("{base}-review-condition"),
        }
    }
}

/// A judgment's draft: the execution, the version and the judgments it
/// allowed when the first touch pinned them, the judgment (none until
/// chosen), the reason, the risk and conditions and the review condition.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct JudgmentDraft {
    pub(crate) number: u64,
    pub(crate) version: u64,
    pub(crate) allowed: Vec<ExecutionJudgmentWire>,
    pub(crate) judgment: Option<ExecutionJudgmentWire>,
    pub(crate) reason: String,
    pub(crate) conditions: String,
    pub(crate) review_condition: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum JudgmentEdit {
    Judgment(ExecutionJudgmentWire),
    Reason(String),
    Conditions(String),
    ReviewCondition(String),
}

/// What a judgment reads at each touch: the execution, its current version
/// and the judgments the viewer may state now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct JudgmentCtx {
    pub(crate) number: u64,
    pub(crate) version: u64,
    pub(crate) allowed: Vec<ExecutionJudgmentWire>,
}

/// What the request of a draft without a judgment would carry; as with
/// [`NO_REVERSIBILITY`], it is never sent.
const NO_EXECUTION_JUDGMENT: ExecutionJudgmentWire = ExecutionJudgmentWire::Stop;

/// A required judge's judgment on an execution, drafted against the
/// execution's version and the judgments allowed then, which the first touch
/// pins. The risk and conditions are required except for Stop.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExecutionJudgmentSpec;

impl FormSpec for ExecutionJudgmentSpec {
    type Draft = JudgmentDraft;
    type Field = JudgmentField;
    type Edit = JudgmentEdit;
    type Ctx = JudgmentCtx;
    type Request = StateExecutionJudgmentWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &JudgmentCtx) -> JudgmentDraft {
        JudgmentDraft {
            number: ctx.number,
            version: ctx.version,
            allowed: ctx.allowed.clone(),
            ..JudgmentDraft::default()
        }
    }

    fn apply(draft: &mut JudgmentDraft, edit: JudgmentEdit) -> JudgmentField {
        match edit {
            JudgmentEdit::Judgment(judgment) => {
                draft.judgment = Some(judgment);
                JudgmentField::Judgment
            }
            JudgmentEdit::Reason(text) => {
                draft.reason = text;
                JudgmentField::Reason
            }
            JudgmentEdit::Conditions(text) => {
                draft.conditions = text;
                JudgmentField::Conditions
            }
            JudgmentEdit::ReviewCondition(text) => {
                draft.review_condition = text;
                JudgmentField::ReviewCondition
            }
        }
    }

    fn validate(draft: &JudgmentDraft) -> Issues<JudgmentField> {
        let chosen = draft
            .judgment
            .filter(|judgment| draft.allowed.contains(judgment));
        let conditions = if draft.conditions.trim().is_empty() {
            chosen
                .is_some_and(|judgment| judgment != ExecutionJudgmentWire::Stop)
                .then_some(Msg::ConditionsRequired)
        } else {
            block_issue(
                &draft.conditions,
                [
                    Msg::ConditionsRequired,
                    Msg::ConditionsControl,
                    Msg::ConditionsTooLong,
                ],
            )
        };
        issues_of([
            (
                JudgmentField::Judgment,
                chosen.is_none().then_some(Msg::ChooseJudgment),
            ),
            (
                JudgmentField::Reason,
                block_issue(
                    &draft.reason,
                    [
                        Msg::JudgmentReasonRequired,
                        Msg::ReasonControl,
                        Msg::ReasonTooLong,
                    ],
                ),
            ),
            (JudgmentField::Conditions, conditions),
            (
                JudgmentField::ReviewCondition,
                text_issue(
                    &draft.review_condition,
                    REVIEW_CHARS,
                    true,
                    [
                        Msg::ReviewConditionRequired,
                        Msg::ReviewConditionControl,
                        Msg::ReviewConditionTooLong,
                    ],
                ),
            ),
        ])
    }

    /// The judgment decides whether the risk and conditions are required.
    fn revalidates(field: JudgmentField) -> bool {
        field == JudgmentField::Judgment
    }

    fn request(topic_id: Uuid, draft: &JudgmentDraft) -> StateExecutionJudgmentWire {
        let conditions = draft.conditions.trim();
        StateExecutionJudgmentWire {
            command_id: Uuid::nil(),
            topic_id,
            number: draft.number,
            version: draft.version,
            judgment: draft.judgment.unwrap_or(NO_EXECUTION_JUDGMENT),
            reason: draft.reason.trim().to_owned(),
            conditions: (!conditions.is_empty()).then(|| conditions.to_owned()),
            review_condition: draft.review_condition.trim().to_owned(),
        }
    }

    fn field_id(field: JudgmentField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<JudgmentField> {
        server_field_name(refusal, |name| JudgmentField::of_name(name).is_some())
            .and_then(JudgmentField::of_name)
    }
}

// ── A reconsideration's "no change needed" ─────────────────────────────────

/// The one field of a no-change confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum NoChangeField {
    Reason,
}

/// A confirmation's draft: the reconsideration and the topic version it is
/// drafted at (pinned by the first touch), and the reason.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NoChangeDraft {
    pub(crate) reconsideration: u64,
    pub(crate) topic_version: u64,
    pub(crate) reason: String,
}

/// What a confirmation reads at each touch: the reconsideration and the
/// current topic version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NoChangeCtx {
    pub(crate) reconsideration: u64,
    pub(crate) topic_version: u64,
}

/// A related member's confirmation that an open reconsideration needs no
/// change, drafted at the topic version the first touch pins.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NoChangeSpec;

impl FormSpec for NoChangeSpec {
    type Draft = NoChangeDraft;
    type Field = NoChangeField;
    type Edit = String;
    type Ctx = NoChangeCtx;
    type Request = ConfirmNoChangeNeededWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &NoChangeCtx) -> NoChangeDraft {
        NoChangeDraft {
            reconsideration: ctx.reconsideration,
            topic_version: ctx.topic_version,
            reason: String::new(),
        }
    }

    fn apply(draft: &mut NoChangeDraft, reason: String) -> NoChangeField {
        draft.reason = reason;
        NoChangeField::Reason
    }

    fn validate(draft: &NoChangeDraft) -> Issues<NoChangeField> {
        issues_of([(
            NoChangeField::Reason,
            block_issue(
                &draft.reason,
                [
                    Msg::NoChangeReasonRequired,
                    Msg::ReasonControl,
                    Msg::ReasonTooLong,
                ],
            ),
        )])
    }

    fn revalidates(_: NoChangeField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &NoChangeDraft) -> ConfirmNoChangeNeededWire {
        ConfirmNoChangeNeededWire {
            command_id: Uuid::nil(),
            topic_id,
            reconsideration: draft.reconsideration,
            topic_version: draft.topic_version,
            reason: draft.reason.trim().to_owned(),
        }
    }

    fn field_id(_: NoChangeField, base: &str) -> String {
        format!("{base}-reason")
    }

    fn server_field(refusal: Rejection) -> Option<NoChangeField> {
        server_field_name(refusal, |name| {
            name == crate::machine_text::RECONSIDERATION_REASON
        })
        .map(|_| NoChangeField::Reason)
    }
}

// ── The frame's stores ─────────────────────────────────────────────────────

/// Which impact form a receipt confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ImpactFormKind {
    Raise,
    Judge,
    Register,
    Progress,
    Completion,
    Judgment,
    NoChange,
}

/// What the server answered a confirmed impact form with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ImpactReceipt {
    Objection(ScopeObjectionResultWire),
    Execution(ExecutionResultWire),
    NoChange(NoChangeResultWire),
}

/// The frame's states of the S-09 forms, one store per kind (see
/// [`crate::form::FormStore`]): an objection and a registration by the nil
/// key, an objection's judgment by its objection's [`number_key`], an
/// execution's progress and completion notes by [`progress_key`], a
/// judgment on it by its [`number_key`] and a reconsideration's no-change
/// confirmation by its reconsideration's. `receipts` holds the last confirmed
/// receipt of each form, so its success sentence says what the server
/// recorded and a late confirmation only ever tells its own form.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ImpactForms {
    pub(crate) raise: FormStore<RaiseObjectionSpec>,
    pub(crate) judge: FormStore<JudgeObjectionSpec>,
    pub(crate) register: FormStore<RegisterExecutionSpec>,
    pub(crate) progress: FormStore<ProgressSpec>,
    pub(crate) judgment: FormStore<ExecutionJudgmentSpec>,
    pub(crate) no_change: FormStore<NoChangeSpec>,
    pub(crate) receipts: Signal<BTreeMap<(ImpactFormKind, Uuid), ImpactReceipt>>,
}

/// What a confirmed command tells the frame: its receipt, for the form
/// (`kind`, `key`) it confirmed.
pub(crate) fn record_receipt(
    receipts: Signal<BTreeMap<(ImpactFormKind, Uuid), ImpactReceipt>>,
    kind: ImpactFormKind,
    key: Uuid,
    receipt: ImpactReceipt,
) {
    let mut receipts = receipts;
    receipts.write().insert((kind, key), receipt);
}

/// The stores of the impact forms, created once per topic by the topic
/// frame; a confirmed submission starts the impact and executions reads
/// again (`revision`), a confirmed no-change confirmation the agreement read
/// (`agreement_revision`, the decision area's forms' generation).
pub(crate) fn use_impact_forms(
    revision: Signal<u64>,
    agreement_revision: Signal<u64>,
) -> ImpactForms {
    let receipts = use_signal(BTreeMap::<(ImpactFormKind, Uuid), ImpactReceipt>::new);
    let raised = use_callback(move |(key, receipt): (Uuid, ScopeObjectionResultWire)| {
        record_receipt(
            receipts,
            ImpactFormKind::Raise,
            key,
            ImpactReceipt::Objection(receipt),
        );
    });
    let judged = use_callback(move |(key, receipt): (Uuid, ScopeObjectionResultWire)| {
        record_receipt(
            receipts,
            ImpactFormKind::Judge,
            key,
            ImpactReceipt::Objection(receipt),
        );
    });
    let registered = use_callback(move |(key, receipt): (Uuid, ExecutionResultWire)| {
        record_receipt(
            receipts,
            ImpactFormKind::Register,
            key,
            ImpactReceipt::Execution(receipt),
        );
    });
    let progressed = use_callback(move |(key, receipt): (Uuid, ExecutionResultWire)| {
        let kind = if completes_key(key) {
            ImpactFormKind::Completion
        } else {
            ImpactFormKind::Progress
        };
        record_receipt(receipts, kind, key, ImpactReceipt::Execution(receipt));
    });
    let stated = use_callback(move |(key, receipt): (Uuid, ExecutionResultWire)| {
        record_receipt(
            receipts,
            ImpactFormKind::Judgment,
            key,
            ImpactReceipt::Execution(receipt),
        );
    });
    let confirmed = use_callback(move |(key, receipt): (Uuid, NoChangeResultWire)| {
        record_receipt(
            receipts,
            ImpactFormKind::NoChange,
            key,
            ImpactReceipt::NoChange(receipt),
        );
    });
    ImpactForms {
        raise: use_form_store_with(revision, Some(raised)),
        judge: use_form_store_with(revision, Some(judged)),
        register: use_form_store_with(revision, Some(registered)),
        progress: use_form_store_with(revision, Some(progressed)),
        judgment: use_form_store_with(revision, Some(stated)),
        no_change: use_form_store_with(agreement_revision, Some(confirmed)),
        receipts,
    }
}

impl ImpactForms {
    /// An explicit read again of the impact read, seen by the frame whether
    /// or not the impact screen shows the forms.
    pub(crate) fn observe_reload(self, generation: u64) {
        self.raise.observe_reload(generation);
        self.judge.observe_reload(generation);
        self.register.observe_reload(generation);
        self.progress.observe_reload(generation);
        self.judgment.observe_reload(generation);
    }

    /// An explicit read again of the agreement read, which the no-change
    /// confirmation is drafted against, seen by the frame whether or not the
    /// decision screen shows it.
    pub(crate) fn observe_agreement_reload(self, generation: u64) {
        self.no_change.observe_reload(generation);
    }

    /// What a coded refusal of the topic does: nothing protected stays.
    pub(crate) fn reset(self) {
        self.raise.reset();
        self.judge.reset();
        self.register.reset();
        self.progress.reset();
        self.judgment.reset();
        self.no_change.reset();
        let mut receipts = self.receipts;
        receipts.write().clear();
    }
}

/// The frame's watch on the impact and agreement reads: each explicit read
/// again they apply reaches the impact forms drafted against them, whichever
/// screen is shown.
pub(crate) fn use_impact_reload(
    forms: ImpactForms,
    impact: PanelRead<ImpactSnapshot>,
    agreement: PanelRead<AgreementSnapshot>,
) {
    let reload = impact.snapshot().map(|snapshot| snapshot.reload);
    use_effect(use_reactive!(|reload| {
        if let Some(generation) = reload {
            forms.observe_reload(generation);
        }
    }));
    let agreement_reload = agreement.snapshot().map(|snapshot| snapshot.reload);
    use_effect(use_reactive!(|agreement_reload| {
        if let Some(generation) = agreement_reload {
            forms.observe_agreement_reload(generation);
        }
    }));
}

/// The success sentence of an impact form: what its last confirmed receipt
/// says the server recorded (an objection's or execution's number; whether a
/// judgment decided the objection, and for an accepted one who is now a
/// related member, by the read's handle of the objector; whether a judgment
/// on an execution now holds, and which, in `t`'s words; whether a no-change
/// confirmation closed the reconsideration). Without a receipt the sentence
/// is never shown; the plain one stands in.
pub(crate) fn impact_outcome(
    t: Text,
    form: ImpactFormKind,
    receipt: Option<&ImpactReceipt>,
    read: Option<&ImpactReviewWire>,
) -> Msg {
    let (objection, execution, no_change) = match receipt {
        Some(ImpactReceipt::Objection(result)) => (Some(result), None, None),
        Some(ImpactReceipt::Execution(result)) => (None, Some(result), None),
        Some(ImpactReceipt::NoChange(result)) => (None, None, Some(result)),
        None => (None, None, None),
    };
    match form {
        ImpactFormKind::Raise => Msg::ScopeObjectionRaised {
            number: objection.map_or_else(
                || {
                    read.and_then(|data| data.scope.viewer_open_objection)
                        .unwrap_or_default()
                },
                |result| result.objection,
            ),
        },
        ImpactFormKind::Judge => match objection {
            None => Msg::ScopeJudgedPending,
            Some(result) => match result.outcome {
                None => Msg::ScopeJudgedPending,
                Some(ScopeOutcomeWire::Rejected) => Msg::ScopeJudgedRejected,
                Some(ScopeOutcomeWire::Accepted) => Msg::ScopeJudgedAccepted {
                    objector: read
                        .and_then(|data| {
                            data.scope
                                .objections
                                .iter()
                                .find(|objection| objection.objection == result.objection)
                        })
                        .map(|objection| objection.objector.clone())
                        .unwrap_or_default(),
                },
            },
        },
        ImpactFormKind::Register => Msg::ExecutionRegistered {
            number: execution.map_or(0, |result| result.number),
        },
        ImpactFormKind::Progress => Msg::ProgressRecorded,
        ImpactFormKind::Completion => Msg::CompletionRecorded,
        ImpactFormKind::Judgment => match execution.and_then(|result| result.held) {
            Some(held) => Msg::JudgmentHolds {
                kind: t.get(kind(held)).into_owned(),
            },
            None => Msg::JudgmentPending,
        },
        ImpactFormKind::NoChange => match no_change {
            Some(result) if result.closed => Msg::NoChangeClosed {
                reconsideration: result.reconsideration,
            },
            Some(result) => Msg::NoChangeStillOpen {
                reconsideration: result.reconsideration,
            },
            None => Msg::NoChangeStillOpen { reconsideration: 0 },
        },
    }
}

// ── The forms as drawn ─────────────────────────────────────────────────────

/// An objection as drawn: how the decision affects the member and why they
/// should take part, then who will see it before the submit.
#[component]
pub(crate) fn RaiseObjectionView(
    base: String,
    draft: RaiseDraft,
    issues: Issues<RaiseField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<RaiseEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: RaiseField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::RaiseScopeObjectionFormName).into_owned(),
            submit: t.get(Msg::RaiseScopeObjectionSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::RaiseScopeObjectionHelp).into_owned(),
            InputControl {
                id: RaiseField::Impact.id(&base),
                label: t.get(Msg::ScopeImpactLabel).into_owned(),
                multiline: true,
                value: Some(draft.impact.clone()),
                error: error(RaiseField::Impact),
                oninput: move |event: FormEvent| onedit.call(RaiseEdit::Impact(event.value())),
            }
            InputControl {
                id: RaiseField::Reason.id(&base),
                label: t.get(Msg::ScopeReasonLabel).into_owned(),
                multiline: true,
                value: Some(draft.reason.clone()),
                error: error(RaiseField::Reason),
                oninput: move |event: FormEvent| onedit.call(RaiseEdit::Reason(event.value())),
            }
        }
    }
}

/// A judgment as drawn: Accept or Reject (none chosen in advance) and the
/// reason, then who will see it before the submit.
#[component]
pub(crate) fn JudgeObjectionView(
    base: String,
    number: u64,
    draft: JudgeDraft,
    issues: Issues<JudgeField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<JudgeEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: JudgeField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let group = JudgeField::Judgment.id(&base);
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::JudgeObjectionFormName { number }).into_owned(),
            submit: t.get(Msg::JudgeObjectionSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::JudgeObjectionHelp).into_owned(),
            ChoiceGroup {
                id: group.clone(),
                legend: t.get(Msg::JudgmentLabel).into_owned(),
                error: error(JudgeField::Judgment),
                for judgment in [ScopeJudgmentWire::Accept, ScopeJudgmentWire::Reject] {
                    RadioOption {
                        key: "{judgment_value(judgment)}",
                        id: "{group}-{judgment_value(judgment)}",
                        name: "{group}",
                        value: judgment_value(judgment),
                        label: t.get(judgment_text(judgment)).into_owned(),
                        checked: draft.judgment == Some(judgment),
                        onchange: move |_| onedit.call(JudgeEdit::Judgment(judgment)),
                    }
                }
            }
            InputControl {
                id: JudgeField::Reason.id(&base),
                label: t.get(Msg::ScopeJudgeReasonLabel).into_owned(),
                multiline: true,
                value: Some(draft.reason.clone()),
                error: error(JudgeField::Reason),
                oninput: move |event: FormEvent| onedit.call(JudgeEdit::Reason(event.value())),
            }
        }
    }
}

/// A registration as drawn: the name, the description, the assignee among
/// the related members and the reversibility (neither chosen in advance),
/// then the official version it links to before the submit.
#[component]
pub(crate) fn RegisterExecutionView(
    base: String,
    assignable: Vec<String>,
    draft: RegisterDraft,
    issues: Issues<RegisterField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<RegisterEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: RegisterField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let assignees: Vec<(String, String)> = assignable
        .iter()
        .map(|handle| (handle.clone(), handle.clone()))
        .collect();
    let reversibilities: Vec<(String, String)> = [
        (ReversibilityWire::Reversible, Msg::Reversible),
        (ReversibilityWire::Irreversible, Msg::Irreversible),
        (
            ReversibilityWire::Unclassified,
            Msg::ReversibilityUnclassifiedOption,
        ),
    ]
    .into_iter()
    .map(|(reversibility, label)| {
        (
            reversibility_value(reversibility).to_owned(),
            t.get(label).into_owned(),
        )
    })
    .collect();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::RegisterExecutionFormName).into_owned(),
            submit: t.get(Msg::RegisterExecutionSubmit).into_owned(),
            working: t.get(Msg::RegisterExecutionWorking).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::RegisterLinksTo { official_version: draft.official_version }).into_owned(),
            InputControl {
                id: RegisterField::Name.id(&base),
                label: t.get(Msg::ExecutionNameLabel).into_owned(),
                value: Some(draft.name.clone()),
                error: error(RegisterField::Name),
                oninput: move |event: FormEvent| onedit.call(RegisterEdit::Name(event.value())),
            }
            InputControl {
                id: RegisterField::Description.id(&base),
                label: t.get(Msg::ExecutionDescriptionLabel).into_owned(),
                multiline: true,
                value: Some(draft.description.clone()),
                error: error(RegisterField::Description),
                oninput: move |event: FormEvent| onedit.call(RegisterEdit::Description(event.value())),
            }
            SelectControl {
                id: RegisterField::Assignee.id(&base),
                label: t.get(Msg::AssigneeLabel).into_owned(),
                options: assignees,
                value: draft.assignee.clone(),
                placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                error: error(RegisterField::Assignee),
                onchange: move |event: FormEvent| onedit.call(RegisterEdit::Assignee(event.value())),
            }
            SelectControl {
                id: RegisterField::Reversibility.id(&base),
                label: t.get(Msg::ReversibilityLabel).into_owned(),
                options: reversibilities,
                value: draft.reversibility.map(reversibility_value).unwrap_or_default().to_owned(),
                placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                error: error(RegisterField::Reversibility),
                onchange: move |event: FormEvent| onedit.call(RegisterEdit::Reversibility(event.value())),
            }
        }
    }
}

/// A progress or completion note as drawn: the one note and the submit.
#[component]
pub(crate) fn ProgressView(
    base: String,
    draft: ProgressDraft,
    issues: Issues<ProgressField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<String>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let (name, submit, working, label) = if draft.completes {
        (
            Msg::CompletionFormName,
            Msg::CompletionSubmit,
            Msg::CompletionWorking,
            Msg::CompletionNoteLabel,
        )
    } else {
        (
            Msg::ProgressFormName,
            Msg::ProgressSubmit,
            Msg::ProgressWorking,
            Msg::ProgressNoteLabel,
        )
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(name).into_owned(),
            submit: t.get(submit).into_owned(),
            working: t.get(working).into_owned(),
            busy,
            status,
            onsubmit,
            InputControl {
                id: ProgressSpec::field_id(ProgressField::Note, &base),
                label: t.get(label).into_owned(),
                multiline: true,
                value: Some(draft.note.clone()),
                error: issues.message_of(ProgressField::Note).map(|message| t.get(message.clone()).into_owned()),
                oninput: move |event: FormEvent| onedit.call(event.value()),
            }
        }
    }
}

/// A judgment on an execution as drawn: the judgments allowed when the draft
/// was pinned (none chosen in advance), the reason, the risk and conditions
/// with when they are required, and the review condition; then who will see
/// it before the submit.
#[component]
pub(crate) fn ExecutionJudgmentView(
    base: String,
    draft: JudgmentDraft,
    issues: Issues<JudgmentField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<JudgmentEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: JudgmentField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let group = JudgmentField::Judgment.id(&base);
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::ExecutionJudgmentFormName).into_owned(),
            submit: t.get(Msg::ExecutionJudgmentSubmit).into_owned(),
            working: t.get(Msg::ExecutionJudgmentWorking).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::ExecutionJudgmentNote).into_owned(),
            ChoiceGroup {
                id: group.clone(),
                legend: t.get(Msg::JudgmentLabel).into_owned(),
                error: error(JudgmentField::Judgment),
                for judgment in draft.allowed.iter().copied() {
                    RadioOption {
                        key: "{execution_judgment_value(judgment)}",
                        id: "{group}-{execution_judgment_value(judgment)}",
                        name: "{group}",
                        value: execution_judgment_value(judgment),
                        label: t.get(kind(judgment)).into_owned(),
                        checked: draft.judgment == Some(judgment),
                        onchange: move |_| onedit.call(JudgmentEdit::Judgment(judgment)),
                    }
                }
            }
            InputControl {
                id: JudgmentField::Reason.id(&base),
                label: t.get(Msg::ReasonLabel).into_owned(),
                multiline: true,
                value: Some(draft.reason.clone()),
                error: error(JudgmentField::Reason),
                oninput: move |event: FormEvent| onedit.call(JudgmentEdit::Reason(event.value())),
            }
            InputControl {
                id: JudgmentField::Conditions.id(&base),
                label: t.get(Msg::RiskConditionsLabel).into_owned(),
                multiline: true,
                value: Some(draft.conditions.clone()),
                hint: t.get(Msg::ConditionsHint).into_owned(),
                error: error(JudgmentField::Conditions),
                oninput: move |event: FormEvent| onedit.call(JudgmentEdit::Conditions(event.value())),
            }
            InputControl {
                id: JudgmentField::ReviewCondition.id(&base),
                label: t.get(Msg::ReviewConditionLabel).into_owned(),
                multiline: true,
                value: Some(draft.review_condition.clone()),
                error: error(JudgmentField::ReviewCondition),
                oninput: move |event: FormEvent| onedit.call(JudgmentEdit::ReviewCondition(event.value())),
            }
        }
    }
}

/// "Raise a participation objection" on the frame's state, in the
/// participation scope section. `allowed`: the read lets the member object
/// and they have no open objection; the form stays offered while a request
/// of it is in flight or its outcome unknown, even once the read shows the
/// objection it may have recorded.
#[component]
pub(crate) fn RaiseObjectionForm(
    topic_id: Uuid,
    allowed: bool,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let forms = frame.impact_forms;
    let base = "raise-scope-objection".to_owned();
    let form = use_form(
        forms.raise,
        Uuid::nil(),
        topic_id,
        base.clone(),
        reload_generation,
    );
    let (draft, issues, status, busy) = form.shown(&());
    let offered = action_offered(allowed, &form.slot.model.read());
    let outcome = impact_outcome(
        t,
        ImpactFormKind::Raise,
        forms
            .receipts
            .read()
            .get(&(ImpactFormKind::Raise, Uuid::nil())),
        reads.impact.as_deref(),
    );
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::RaiseScopeObjectionOpen,
            outcome,
            offered,
            on_demand,
            data: reads,
            RaiseObjectionView {
                base,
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

/// "Judge this objection" on the frame's state, at the end of the
/// objection's record: offered to a required party while the objection is
/// open, and while a request of it is in flight or its outcome unknown.
#[component]
pub(crate) fn JudgeObjectionForm(
    topic_id: Uuid,
    objection: ScopeObjectionWire,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let forms = frame.impact_forms;
    let number = objection.objection;
    let key = number_key(number);
    let base = format!("judge-scope-objection-{number}");
    let form = use_form(forms.judge, key, topic_id, base.clone(), reload_generation);
    let ctx = JudgeCtx {
        objection: number,
        version: objection.version,
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let allowed = is_open(&objection) && objection.viewer_may_judge;
    let offered = action_offered(allowed, &form.slot.model.read());
    let outcome = impact_outcome(
        t,
        ImpactFormKind::Judge,
        forms.receipts.read().get(&(ImpactFormKind::Judge, key)),
        reads.impact.as_deref(),
    );
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::JudgeObjectionOpen,
            outcome,
            offered,
            on_demand,
            data: reads,
            JudgeObjectionView {
                base,
                number,
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&ctx, edit),
                onsubmit: move |_| submitting.submit(&ctx),
            }
        }
    }
}

/// "Register an execution" on the frame's state, after the executions:
/// offered to a related member once the decision is official, and while a
/// request of it is in flight or its outcome unknown.
#[component]
pub(crate) fn RegisterExecutionForm(
    topic_id: Uuid,
    data: Rc<ExecutionsWire>,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let forms = frame.impact_forms;
    let base = "register-execution".to_owned();
    let form = use_form(
        forms.register,
        Uuid::nil(),
        topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = RegisterCtx {
        official_version: data.current_official_version.unwrap_or_default(),
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let allowed = data.viewer_may_register && data.current_official_version.is_some();
    let offered = action_offered(allowed, &form.slot.model.read());
    let outcome = impact_outcome(
        t,
        ImpactFormKind::Register,
        forms
            .receipts
            .read()
            .get(&(ImpactFormKind::Register, Uuid::nil())),
        reads.impact.as_deref(),
    );
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::RegisterExecutionOpen,
            outcome,
            offered,
            on_demand,
            data: reads,
            RegisterExecutionView {
                base,
                assignable: data.assignable.clone(),
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&ctx, edit),
                onsubmit: move |_| submitting.submit(&ctx),
            }
        }
    }
}

/// "Add a progress note" (`completes = false`) or "Record the completion" on
/// the frame's state, in the execution's record: offered while the viewer may
/// record progress and the execution is neither completed nor stopped or
/// halted, and while a request of it is in flight or its outcome unknown.
#[component]
pub(crate) fn ProgressForm(
    topic_id: Uuid,
    execution: ExecutionWire,
    completes: bool,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let forms = frame.impact_forms;
    let number = execution.number;
    let key = progress_key(number, completes);
    let (base, label, form_kind) = if completes {
        (
            format!("record-completion-{number}"),
            Msg::CompletionOpen,
            ImpactFormKind::Completion,
        )
    } else {
        (
            format!("record-progress-{number}"),
            Msg::ProgressOpen,
            ImpactFormKind::Progress,
        )
    };
    let form = use_form(
        forms.progress,
        key,
        topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = ProgressCtx {
        number,
        version: execution.version,
        completes,
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let allowed = execution.viewer_may_record_progress
        && !execution.completed
        && !refuses_progress(execution.state);
    let offered = action_offered(allowed, &form.slot.model.read());
    let outcome = impact_outcome(
        t,
        form_kind,
        forms.receipts.read().get(&(form_kind, key)),
        reads.impact.as_deref(),
    );
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label,
            outcome,
            offered,
            on_demand,
            data: reads,
            ProgressView {
                base,
                draft,
                issues,
                status,
                busy,
                onedit: move |note| editing.edit(&ctx, note),
                onsubmit: move |_| submitting.submit(&ctx),
            }
        }
    }
}

/// "State your judgment" on the frame's state, in the execution's record:
/// offered while the read allows the viewer a judgment, and while a request
/// of it is in flight or its outcome unknown, even once a judgment holds and
/// none is allowed any more.
#[component]
pub(crate) fn ExecutionJudgmentForm(
    topic_id: Uuid,
    execution: ExecutionWire,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let forms = frame.impact_forms;
    let number = execution.number;
    let key = number_key(number);
    let base = format!("state-judgment-{number}");
    let form = use_form(
        forms.judgment,
        key,
        topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = JudgmentCtx {
        number,
        version: execution.version,
        allowed: execution.allowed_judgments.clone(),
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let allowed = !execution.allowed_judgments.is_empty();
    let offered = action_offered(allowed, &form.slot.model.read());
    let outcome = impact_outcome(
        t,
        ImpactFormKind::Judgment,
        forms.receipts.read().get(&(ImpactFormKind::Judgment, key)),
        reads.impact.as_deref(),
    );
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form);
    let (editing_ctx, submitting_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::ExecutionJudgmentOpen,
            outcome,
            offered,
            on_demand,
            data: reads,
            ExecutionJudgmentView {
                base,
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&editing_ctx, edit),
                onsubmit: move |_| submitting.submit(&submitting_ctx),
            }
        }
    }
}

/// A no-change confirmation as drawn: why no change is needed, then who will
/// see it before the submit.
#[component]
pub(crate) fn NoChangeView(
    base: String,
    draft: NoChangeDraft,
    issues: Issues<NoChangeField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<String>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::NoChangeFormName).into_owned(),
            submit: t.get(Msg::NoChangeSubmit).into_owned(),
            working: t.get(Msg::NoChangeWorking).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::NoChangeHelp).into_owned(),
            InputControl {
                id: NoChangeSpec::field_id(NoChangeField::Reason, &base),
                label: t.get(Msg::NoChangeReasonLabel).into_owned(),
                multiline: true,
                value: Some(draft.reason.clone()),
                error: issues.message_of(NoChangeField::Reason).map(|message| t.get(message.clone()).into_owned()),
                oninput: move |event: FormEvent| onedit.call(event.value()),
            }
        }
    }
}

/// "Confirm that no change is needed" on the frame's state, in the decision
/// area right after the open reconsideration's section: for the agreement
/// read's reconsideration, open or closed, so a confirmation whose outcome is
/// unknown, or the success sentence of the one that closed it, stays when
/// the section goes. A confirmation of an earlier reconsideration that the
/// read no longer holds (a later one opened since) follows it while its
/// request is in flight or its outcome unknown, oldest first, so it can still
/// be confirmed by sending it again; once settled it goes. `reads` holds the
/// agreement read the confirmation lands in.
#[component]
pub(crate) fn NoChangeDisclosure(
    topic_id: Uuid,
    topic_version: u64,
    reconsideration: Option<ReconsiderationWire>,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let current = reconsideration.as_ref().map(|item| item.reconsideration);
    let mut earlier: Vec<(u64, u64)> = frame
        .impact_forms
        .no_change
        .unsettled()
        .into_iter()
        .filter_map(|(key, slot)| {
            let number = u64::try_from(key.as_u128()).ok()?;
            Some((number, slot.model.peek().draft.topic_version))
        })
        .filter(|(number, _)| Some(*number) != current)
        .collect();
    earlier.sort_unstable();
    rsx! {
        if let Some(item) = reconsideration {
            NoChangeConfirmation {
                key: "{item.reconsideration}",
                topic_id,
                number: item.reconsideration,
                topic_version,
                allowed: crate::reconsideration::is_open(&item) && item.viewer_may_confirm && !item.viewer_confirmed,
                reads: reads.clone(),
                reload_generation,
            }
        }
        for (number, drafted_at) in earlier {
            NoChangeConfirmation {
                key: "{number}",
                topic_id,
                number,
                topic_version: drafted_at,
                allowed: false,
                reads: reads.clone(),
                reload_generation,
            }
        }
    }
}

/// [`NoChangeDisclosure`] of reconsideration `number`: offered while
/// `allowed` (a related member who has not confirmed while it is open), and
/// while a request of it is in flight or its outcome unknown, even once the
/// reconsideration closed or the read moved on to a later one.
#[component]
fn NoChangeConfirmation(
    topic_id: Uuid,
    number: u64,
    topic_version: u64,
    allowed: bool,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let forms = frame.impact_forms;
    let key = number_key(number);
    let base = format!("confirm-no-change-{number}");
    let form = use_form(
        forms.no_change,
        key,
        topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = NoChangeCtx {
        reconsideration: number,
        topic_version,
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let offered = action_offered(allowed, &form.slot.model.read());
    let outcome = impact_outcome(
        t,
        ImpactFormKind::NoChange,
        forms.receipts.read().get(&(ImpactFormKind::NoChange, key)),
        None,
    );
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::NoChangeOpen,
            outcome,
            offered,
            on_demand,
            data: reads,
            NoChangeView {
                base,
                draft,
                issues,
                status,
                busy,
                onedit: move |reason| editing.edit(&ctx, reason),
                onsubmit: move |_| submitting.submit(&ctx),
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests;
