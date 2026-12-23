// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The forms of the decision screen on the shared form behaviour: proposing
//! a decision wording, revising it and stating a position on it, and the
//! requests the screen sends beyond them (officializing a decision and
//! submitting a wording refinement). Every problem the input alone decides is
//! shown at once in field order with the server's sentence and the first one
//! takes the focus. Everything the member typed or sent lives in the topic
//! frame, so it outlives a move between screens, a closed form and a failed
//! read; the frame sends the requests.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::{
    AgreementActionWire, AgreementCommandWire, DecisionUnderstandingWire, DecisionWordingWire,
    OfficializeDecisionWire, PremiseCandidateWire, TopicAgreementWire,
};
use ideapot_wire::understanding::TopicUnderstandingWire;

use crate::command::{failure, Command, Failure};
use crate::controls::{CheckOption, ChoiceGroup, InputControl, SelectControl};
use crate::form::{
    landing_of_agreement, use_form, use_form_store, FormDisclosure, FormModel, FormRequest,
    FormShell, FormSpec, FormStatus, FormStore, Issue, Issues, Landing, LandingReads, OnDemand,
};
use crate::i18n::{use_text, Msg};
use crate::member_states::{own_understanding, UnderstandingState};
use crate::refusal::Rejection;
use crate::topic_frame::TopicFrameState;
use crate::understanding_forms::{check_blocked, UnderstandingStep, UnderstandingStepLink};
use crate::wording_refinement::{Refinement, RefinementBase, RefinementNote};
use crate::workbench::server_field_name;
use ideapot_wire::MessageCodeWire;

// ── The request ───────────────────────────────────────────────────────────

impl Command for AgreementCommandWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }

    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for AgreementCommandWire {
    type Receipt = Uuid;

    async fn send(self) -> Result<Uuid, ServerFnError> {
        crate::agreement::submit_agreement(self)
            .await
            .map(|recorded| recorded.target_id)
    }

    fn landing(&self, _recorded: &Uuid) -> Option<Landing> {
        Some(landing_of_agreement(&self.action))
    }
}

/// A new S-08 command for `action`.
pub(crate) fn agreement_request(
    topic_id: Uuid,
    action: AgreementActionWire,
) -> AgreementCommandWire {
    AgreementCommandWire {
        command_id: Uuid::now_v7(),
        topic_id,
        action,
    }
}

fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// The most premises a decision wording links.
const MAX_PREMISES: usize = 8;

// ── Propose and revise a decision wording ─────────────────────────────────

/// What has been entered for a wording; a revision also holds the versions it
/// replaces.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WordingDraft {
    /// The topic version the wording is drafted at; pinned by the first touch.
    pub(crate) topic_version: Option<u64>,
    /// A revision's wording version (the one it replaces).
    pub(crate) wording_version: Option<u64>,
    pub(crate) wording: String,
    pub(crate) conditions: String,
    pub(crate) uncertainty: String,
    /// The premises checked.
    pub(crate) premises: Vec<Uuid>,
    /// The candidates in the order the read gave them, so the premises are
    /// requested in recorded order whatever the order of the clicks.
    pub(crate) order: Vec<Uuid>,
    pub(crate) reason: String,
}

impl WordingDraft {
    /// The checked premises that are candidates, in candidate order.
    pub(crate) fn requested_premises(&self) -> Vec<Uuid> {
        self.order
            .iter()
            .copied()
            .filter(|claim_id| self.premises.contains(claim_id))
            .collect()
    }

    /// Whether the member has written anything: a first proposal that is
    /// still there once a decision exists stays where the member can see it.
    pub(crate) fn touched(&self) -> bool {
        *self != Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WordingEdit {
    Wording(String),
    Conditions(String),
    Uncertainty(String),
    Premise { claim_id: Uuid, checked: bool },
    Reason(String),
}

/// The fields of both wording forms; the declaration order is the screen
/// order. A proposal has no reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum WordingField {
    Wording,
    Conditions,
    Uncertainty,
    Premises,
    Reason,
}

impl WordingField {
    fn slug(self) -> &'static str {
        match self {
            WordingField::Wording => "wording",
            WordingField::Conditions => "conditions",
            WordingField::Uncertainty => "uncertainty",
            WordingField::Premises => "premises",
            WordingField::Reason => "reason",
        }
    }

    fn from_server_name(name: &str, revision: bool) -> Option<Self> {
        match name {
            crate::machine_text::DECISION_WORDING => Some(WordingField::Wording),
            crate::machine_text::PREMISES => Some(WordingField::Premises),
            crate::machine_text::REVISION_REASON if revision => Some(WordingField::Reason),
            _ => None,
        }
    }
}

/// What a wording form reads: the agreement read (the topic version, the
/// decision with its versions and premises, the candidates for premises).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WordingCtx {
    pub(crate) data: Rc<TopicAgreementWire>,
}

impl WordingCtx {
    fn candidate_ids(&self) -> Vec<Uuid> {
        self.data
            .premise_candidates
            .iter()
            .map(|candidate| candidate.claim_id)
            .collect()
    }
}

fn apply_wording_edit(draft: &mut WordingDraft, edit: WordingEdit) -> WordingField {
    match edit {
        WordingEdit::Wording(text) => {
            draft.wording = text;
            WordingField::Wording
        }
        WordingEdit::Conditions(text) => {
            draft.conditions = text;
            WordingField::Conditions
        }
        WordingEdit::Uncertainty(text) => {
            draft.uncertainty = text;
            WordingField::Uncertainty
        }
        WordingEdit::Premise { claim_id, checked } => {
            draft.premises.retain(|id| *id != claim_id);
            if checked {
                draft.premises.push(claim_id);
            }
            WordingField::Premises
        }
        WordingEdit::Reason(text) => {
            draft.reason = text;
            WordingField::Reason
        }
    }
}

/// Every problem the input alone decides; only a revision needs a reason.
pub(crate) fn wording_validate(draft: &WordingDraft, revision: bool) -> Issues<WordingField> {
    let mut issues = Vec::new();
    if blank(&draft.wording) {
        issues.push(Issue {
            field: WordingField::Wording,
            message: Msg::WordingRequired,
        });
    }
    if draft.requested_premises().len() > MAX_PREMISES {
        issues.push(Issue {
            field: WordingField::Premises,
            message: Msg::TooManyPremises,
        });
    }
    if revision && blank(&draft.reason) {
        issues.push(Issue {
            field: WordingField::Reason,
            message: Msg::RevisionReasonRequired,
        });
    }
    Issues::new(issues)
}

fn wording_server_field(refusal: Rejection, revision: bool) -> Option<WordingField> {
    server_field_name(refusal, |name| {
        WordingField::from_server_name(name, revision).is_some()
    })
    .and_then(|name| WordingField::from_server_name(name, revision))
}

/// Pins what a wording draft that no longer follows the read lacks: the
/// topic version (and, for a revision, the wording version) after a conflict,
/// and a candidate that came later.
fn refresh_wording_pin(draft: &mut WordingDraft, ctx: &WordingCtx, revision: bool) {
    draft.topic_version.get_or_insert(ctx.data.topic_version);
    if revision {
        if let Some(decision) = &ctx.data.decision {
            draft
                .wording_version
                .get_or_insert(decision.wording_version);
        }
    }
    for claim_id in ctx.candidate_ids() {
        if !draft.order.contains(&claim_id) {
            draft.order.push(claim_id);
        }
    }
}

/// The proposal of a first decision wording: nothing to start from, so the
/// draft is always the member's own.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProposeWordingSpec;

impl FormSpec for ProposeWordingSpec {
    type Draft = WordingDraft;
    type Field = WordingField;
    type Edit = WordingEdit;
    type Ctx = WordingCtx;
    type Request = AgreementCommandWire;
    const FOLLOWS_READ: bool = false;

    fn initial(ctx: &WordingCtx) -> WordingDraft {
        WordingDraft {
            topic_version: Some(ctx.data.topic_version),
            order: ctx.candidate_ids(),
            ..WordingDraft::default()
        }
    }

    fn apply(draft: &mut WordingDraft, edit: WordingEdit) -> WordingField {
        apply_wording_edit(draft, edit)
    }

    fn validate(draft: &WordingDraft) -> Issues<WordingField> {
        wording_validate(draft, false)
    }

    fn revalidates(_: WordingField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &WordingDraft) -> AgreementCommandWire {
        agreement_request(
            topic_id,
            AgreementActionWire::ProposeDecision {
                topic_version: draft.topic_version.unwrap_or_default(),
                wording: draft.wording.clone(),
                conditions: draft.conditions.clone(),
                uncertainty: draft.uncertainty.clone(),
                premises: draft.requested_premises(),
            },
        )
    }

    fn field_id(field: WordingField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    fn server_field(refusal: Rejection) -> Option<WordingField> {
        wording_server_field(refusal, false)
    }

    fn keeps_on_read_again(draft: &mut WordingDraft) -> bool {
        draft.topic_version = None;
        true
    }

    fn refresh_pin(draft: &mut WordingDraft, ctx: &WordingCtx) {
        refresh_wording_pin(draft, ctx, false);
    }
}

/// The revision of the decision wording: it starts from the current wording
/// (its text, conditions, uncertainty and premises) until the first edit pins
/// the versions it was drafted against.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReviseWordingSpec;

impl FormSpec for ReviseWordingSpec {
    type Draft = WordingDraft;
    type Field = WordingField;
    type Edit = WordingEdit;
    type Ctx = WordingCtx;
    type Request = AgreementCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &WordingCtx) -> WordingDraft {
        let Some(decision) = &ctx.data.decision else {
            return WordingDraft {
                topic_version: Some(ctx.data.topic_version),
                order: ctx.candidate_ids(),
                ..WordingDraft::default()
            };
        };
        WordingDraft {
            topic_version: Some(ctx.data.topic_version),
            wording_version: Some(decision.wording_version),
            wording: decision.wording.clone(),
            conditions: decision.conditions.clone().unwrap_or_default(),
            uncertainty: decision.uncertainty.clone().unwrap_or_default(),
            premises: decision
                .premises
                .iter()
                .map(|premise| premise.claim_id)
                .collect(),
            order: ctx.candidate_ids(),
            reason: String::new(),
        }
    }

    fn apply(draft: &mut WordingDraft, edit: WordingEdit) -> WordingField {
        apply_wording_edit(draft, edit)
    }

    fn validate(draft: &WordingDraft) -> Issues<WordingField> {
        wording_validate(draft, true)
    }

    fn revalidates(_: WordingField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &WordingDraft) -> AgreementCommandWire {
        agreement_request(
            topic_id,
            AgreementActionWire::ReviseDecision {
                topic_version: draft.topic_version.unwrap_or_default(),
                wording_version: draft.wording_version.unwrap_or_default(),
                wording: draft.wording.clone(),
                conditions: draft.conditions.clone(),
                uncertainty: draft.uncertainty.clone(),
                reason: draft.reason.clone(),
                premises: draft.requested_premises(),
            },
        )
    }

    fn field_id(field: WordingField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    fn server_field(refusal: Rejection) -> Option<WordingField> {
        wording_server_field(refusal, true)
    }

    /// The member's wording and reason stay through a conflict; the versions
    /// they were pinned at go, and the next touch pins the current ones.
    fn keeps_on_read_again(draft: &mut WordingDraft) -> bool {
        draft.topic_version = None;
        draft.wording_version = None;
        true
    }

    fn refresh_pin(draft: &mut WordingDraft, ctx: &WordingCtx) {
        refresh_wording_pin(draft, ctx, true);
    }
}

/// What a conflicted first proposal becomes once a decision exists: the
/// revision's draft, on the same text (versions are pinned again at the next
/// touch).
fn proposal_as_revision(proposal: &WordingDraft) -> WordingDraft {
    WordingDraft {
        topic_version: None,
        wording_version: None,
        wording: proposal.wording.clone(),
        conditions: proposal.conditions.clone(),
        uncertainty: proposal.uncertainty.clone(),
        premises: proposal.premises.clone(),
        order: proposal.order.clone(),
        reason: String::new(),
    }
}

/// Whether the proposal form is drawn: a related member while there is no
/// decision, or while a wording the member wrote is still there (a conflicted
/// first proposal that could not move into the revision), and always while a
/// request of the form is in flight or its outcome unknown.
pub(crate) fn proposal_offered(
    viewer_related: bool,
    decision_exists: bool,
    model: &FormModel<ProposeWordingSpec>,
) -> bool {
    viewer_related && (!decision_exists || model.draft.touched()) || model.unsettled()
}

/// An explicit read again for the two wording forms. A first proposal that a
/// conflict refused, when the read now holds a decision, becomes the
/// revision's draft (only while the revision is untouched; an unknown outcome
/// is never moved); the proposal is then empty. Otherwise each form keeps
/// what its kind keeps. Returns whether the proposal moved.
pub(crate) fn observe_wording_reload(
    propose: &mut FormModel<ProposeWordingSpec>,
    revise: &mut FormModel<ReviseWordingSpec>,
    decision_exists: bool,
    generation: u64,
) -> bool {
    revise.observe_reload(generation);
    let moves = propose.reload_is_new(generation)
        && decision_exists
        && propose.retry.conflicted
        && revise.following;
    if moves {
        revise.draft = proposal_as_revision(&propose.draft);
        revise.following = false;
        propose.reset();
        propose.applied_reload = Some(generation);
        return true;
    }
    if propose.reload_is_new(generation) {
        propose.observe_reload(generation);
    }
    false
}

// ── State a decision ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StatementDraft {
    pub(crate) topic_version: Option<u64>,
    pub(crate) wording_version: Option<u64>,
    pub(crate) position: String,
    pub(crate) reason: String,
    pub(crate) audience: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StatementEdit {
    Position(String),
    Reason(String),
    Audience(String),
}

/// The fields of the statement form; the declaration order is the screen
/// order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum StatementField {
    Position,
    Reason,
    Audience,
}

impl StatementField {
    fn slug(self) -> &'static str {
        match self {
            StatementField::Position => "position",
            StatementField::Reason => "reason",
            StatementField::Audience => "audience",
        }
    }

    fn from_server_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::STATEMENT_POSITION => Some(StatementField::Position),
            crate::machine_text::ALIGNMENT_REASON => Some(StatementField::Reason),
            crate::machine_text::REASON_VISIBILITY => Some(StatementField::Audience),
            _ => None,
        }
    }
}

/// What the statement reads: the topic and wording versions it is made at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StatementCtx {
    pub(crate) topic_version: u64,
    pub(crate) wording_version: u64,
}

pub(crate) fn statement_validate(draft: &StatementDraft) -> Issues<StatementField> {
    let mut issues = Vec::new();
    if draft.position.is_empty() {
        issues.push(Issue {
            field: StatementField::Position,
            message: Msg::ChoosePosition,
        });
    }
    if blank(&draft.reason) {
        issues.push(Issue {
            field: StatementField::Reason,
            message: Msg::ReasonRequired,
        });
    }
    if draft.audience.is_empty() {
        issues.push(Issue {
            field: StatementField::Audience,
            message: Msg::ChooseReasonAudience,
        });
    }
    Issues::new(issues)
}

/// A statement on the decision, drafted against the versions it was first
/// touched at.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StatementSpec;

impl FormSpec for StatementSpec {
    type Draft = StatementDraft;
    type Field = StatementField;
    type Edit = StatementEdit;
    type Ctx = StatementCtx;
    type Request = AgreementCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &StatementCtx) -> StatementDraft {
        StatementDraft {
            topic_version: Some(ctx.topic_version),
            wording_version: Some(ctx.wording_version),
            ..StatementDraft::default()
        }
    }

    fn apply(draft: &mut StatementDraft, edit: StatementEdit) -> StatementField {
        match edit {
            StatementEdit::Position(position) => {
                draft.position = position;
                StatementField::Position
            }
            StatementEdit::Reason(text) => {
                draft.reason = text;
                StatementField::Reason
            }
            StatementEdit::Audience(audience) => {
                draft.audience = audience;
                StatementField::Audience
            }
        }
    }

    fn validate(draft: &StatementDraft) -> Issues<StatementField> {
        statement_validate(draft)
    }

    fn revalidates(_: StatementField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &StatementDraft) -> AgreementCommandWire {
        agreement_request(
            topic_id,
            AgreementActionWire::RecordDecisionStatement {
                topic_version: draft.topic_version.unwrap_or_default(),
                wording_version: draft.wording_version.unwrap_or_default(),
                position: draft.position.clone(),
                reason: draft.reason.clone(),
                audience: draft.audience.clone(),
            },
        )
    }

    fn field_id(field: StatementField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    fn server_field(refusal: Rejection) -> Option<StatementField> {
        server_field_name(refusal, |name| {
            StatementField::from_server_name(name).is_some()
        })
        .and_then(StatementField::from_server_name)
    }

    fn keeps_on_read_again(draft: &mut StatementDraft) -> bool {
        draft.topic_version = None;
        draft.wording_version = None;
        true
    }

    fn refresh_pin(draft: &mut StatementDraft, ctx: &StatementCtx) {
        draft.topic_version.get_or_insert(ctx.topic_version);
        draft.wording_version.get_or_insert(ctx.wording_version);
    }
}

// ── Officializing and the refinement: requests the frame sends ────────────

/// The officialization request of the screen: its retained request, whether
/// it is being sent, what it came to and where the confirmed sentence's focus
/// stands. It belongs to the frame: a late answer settles it even while the
/// screen is away, and a screen that comes back later is not pulled to an
/// old status.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct OfficializationState {
    pub(crate) retry: Option<OfficializeDecisionWire>,
    pub(crate) pending: bool,
    /// The official version a confirmed officialization made; said until the
    /// member changes something (`begin`), the screen is left, or the topic
    /// moves past the read that holds it ([`Self::success_shown`]).
    pub(crate) success: Option<u64>,
    /// The topic version of the first read that holds the confirmed
    /// officialization (`None` until there is one).
    pub(crate) success_at: Option<u64>,
    /// The wording version a confirmed refinement was submitted as; ends with
    /// the screen and with the next request (its own expiry on a topic move
    /// is the refinement landing's).
    pub(crate) refinement_success: Option<u64>,
    pub(crate) error: Option<Msg>,
    pub(crate) unknown: bool,
    /// Whether the confirmed officialization's sentence is still to take the
    /// focus, once.
    pub(crate) focus_pending: bool,
    /// Whether the screen that draws it has been left.
    pub(crate) away: bool,
}

impl OfficializationState {
    /// A request starts: any earlier outcome is gone.
    pub(crate) fn begin(&mut self, request: OfficializeDecisionWire) {
        self.retry = Some(request);
        self.pending = true;
        self.error = None;
        self.success = None;
        self.success_at = None;
        self.refinement_success = None;
        self.focus_pending = false;
    }

    /// The server confirmed it. An answer that comes while the screen is away
    /// settles the request but leaves no sentence for the return.
    pub(crate) fn confirmed(&mut self, official_version: u64) {
        self.retry = None;
        self.unknown = false;
        self.pending = false;
        self.success = (!self.away).then_some(official_version);
        self.success_at = None;
        self.focus_pending = !self.away;
    }

    /// The server confirmed a refinement submitted as `wording_version`.
    pub(crate) fn refinement_confirmed(&mut self, wording_version: u64) {
        self.refinement_success = (!self.away).then_some(wording_version);
    }

    /// The read holds the official record this confirmation made
    /// (`official_version`, made at topic `record_topic_version`): the
    /// receipt belongs to that version, not to the read's. A newer official
    /// record is no evidence for an older receipt.
    pub(crate) fn landed(&mut self, official_version: u64, record_topic_version: u64) {
        if self.success_at.is_none() && self.success == Some(official_version) {
            self.success_at = Some(record_topic_version);
        }
    }

    /// The officialization sentence's version while it is still said: not
    /// once the topic, now at `current`, is past the read that holds it.
    pub(crate) fn success_shown(&self, current: Option<u64>) -> Option<u64> {
        let moved = matches!((self.success_at, current), (Some(landed), Some(now)) if now > landed);
        self.success.filter(|_| !moved)
    }

    /// It failed, in the sentence the failure is told in; an unknown outcome
    /// keeps the exact request for the recovery.
    pub(crate) fn failed(&mut self, message: Msg) {
        self.unknown = message == Msg::OfficializationUnknown;
        self.error = Some(message);
        self.pending = false;
    }

    pub(crate) fn focus_applied(&mut self) {
        self.focus_pending = false;
    }

    /// The screen is gone: its success sentences end with it (failures and an
    /// unknown outcome with its retained request stay).
    pub(crate) fn left(&mut self) {
        self.away = true;
        self.focus_pending = false;
        self.success = None;
        self.success_at = None;
        self.refinement_success = None;
    }

    pub(crate) fn returned(&mut self) {
        self.away = false;
    }
}

/// How a failed officialization is told. Only the server's known refusals
/// are told as they are; anything else may or may not have been recorded.
pub(crate) fn officialization_failure(error: &ServerFnError) -> Msg {
    match failure(error) {
        Failure::Unknown => Msg::OfficializationUnknown,
        Failure::Conflict => Msg::OfficializationChanged,
        Failure::Rejected(refusal) => match refusal.code() {
            Some(MessageCodeWire::NotFound) => Msg::TopicUnavailableLine,
            Some(MessageCodeWire::OfficializeNeedsAgreement) => Msg::OfficializationNeedsAgreement,
            Some(MessageCodeWire::AlreadyOfficial) => Msg::OfficializationAlready,
            Some(MessageCodeWire::OfficializeOnlyRelated) => Msg::OfficializationOnlyRelated,
            _ => Msg::OfficializationUnknown,
        },
    }
}

/// The generations the frame's two asynchronous requests are started in:
/// the officialization and the wording refinement. Each is advanced by its
/// own confirmation and both by a reset, so the answer of one request never
/// drops the answer of the other.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct RequestGenerations {
    official: u64,
    refinement: u64,
}

impl RequestGenerations {
    /// Whether the officialization started in `started` still settles.
    pub(crate) fn official_current(&self, started: u64) -> bool {
        self.official == started
    }

    /// Whether the refinement started in `started` still settles.
    pub(crate) fn refinement_current(&self, started: u64) -> bool {
        self.refinement == started
    }

    /// The officialization was confirmed.
    pub(crate) fn official_confirmed(&mut self) {
        self.official += 1;
    }

    /// The refinement was confirmed.
    pub(crate) fn refinement_confirmed(&mut self) {
        self.refinement += 1;
    }

    /// Everything started so far is dropped.
    pub(crate) fn reset(&mut self) {
        self.official += 1;
        self.refinement += 1;
    }
}

/// The frame's states of the S-08 forms and requests: one store per kind of
/// form (see [`crate::form::FormStore`]), the wording editor's refinement,
/// the officialization request, and the generation the frame's asynchronous
/// requests are started in. A coded refusal of the topic clears them all.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct AgreementForms {
    pub(crate) propose: FormStore<ProposeWordingSpec>,
    pub(crate) revise: FormStore<ReviseWordingSpec>,
    pub(crate) statement: FormStore<StatementSpec>,
    /// The wording editor's state (`None` while it is closed).
    pub(crate) refinement: Signal<Option<Refinement>>,
    /// A key that remounts the editor when a suggestion fills it.
    pub(crate) refinement_generation: Signal<u64>,
    /// Where a submitted refinement leaves the focus: the new wording.
    pub(crate) refinement_landing: Signal<OnDemand>,
    pub(crate) officialization: Signal<OfficializationState>,
    /// The read generation the refinement was last compared at.
    refinement_reload: Signal<Option<u64>>,
    /// Advanced by a reset and by the confirmation of its own request: an
    /// answer to a request started before it settles nothing.
    generation: Signal<RequestGenerations>,
    send_official: Callback<OfficializeDecisionWire>,
    send_refinement: Callback<AgreementCommandWire>,
}

/// What the simple view would hide of the frame's agreement state: an
/// officialization or a refinement on its way or without a known result is one
/// unconfirmed request each; otherwise a refinement the member has changed is
/// one unsent form. (An open preview is the screen's, counted there.)
pub(crate) fn held_by_agreement(
    official: &OfficializationState,
    refinement: Option<&Refinement>,
) -> crate::work_mode::Held {
    let unconfirmed = u32::from(official.pending || official.unknown)
        + refinement.map_or(0, |editor| u32::from(editor.pending || editor.unknown));
    crate::work_mode::Held {
        unsent: u32::from(unconfirmed == 0 && refinement.is_some_and(Refinement::holds_input)),
        unconfirmed,
    }
}

/// The stores and requests of the S-08 screen, created once per topic by the
/// topic frame; a confirmed submission starts the agreement read again
/// (`revision`).
pub(crate) fn use_agreement_forms(revision: Signal<u64>) -> AgreementForms {
    let propose = use_form_store(revision);
    let revise = use_form_store(revision);
    let statement = use_form_store(revision);
    let refinement = use_signal(|| None::<Refinement>);
    let refinement_generation = use_signal(|| 0_u64);
    let refinement_landing = use_signal(OnDemand::default);
    let officialization = use_signal(OfficializationState::default);
    let refinement_reload = use_signal(|| None::<u64>);
    let generation = use_signal(RequestGenerations::default);
    let send_official = use_callback(move |request: OfficializeDecisionWire| {
        let mut state = officialization;
        if state.peek().pending {
            return;
        }
        let started = generation.peek().official;
        state.write().begin(request.clone());
        spawn(async move {
            let result = crate::official::officialize_decision(request).await;
            if !generation.peek().official_current(started) {
                return;
            }
            let mut state = officialization;
            let mut generation = generation;
            let mut revision = revision;
            match result {
                Ok(done) => {
                    state.write().confirmed(done.official_version);
                    let mut refinement = refinement;
                    refinement.set(None);
                    generation.write().official_confirmed();
                    revision += 1;
                }
                Err(error) => state.write().failed(officialization_failure(&error)),
            }
        });
    });
    let send_refinement = use_callback(move |request: AgreementCommandWire| {
        let mut refinement = refinement;
        let Some(mut current) = refinement.peek().clone() else {
            return;
        };
        if current.pending {
            return;
        }
        let started = generation.peek().refinement;
        let wording_version = current.base.wording_version;
        current.retry = Some(request.clone());
        current.pending = true;
        current.conflicted = false;
        current.error = None;
        refinement.set(Some(current));
        spawn(async move {
            let result = crate::agreement::submit_agreement(request).await;
            if !generation.peek().refinement_current(started) {
                return;
            }
            let mut refinement = refinement;
            let mut generation = generation;
            let mut revision = revision;
            match result {
                Ok(_) => {
                    refinement.set(None);
                    let mut state = officialization;
                    state.write().refinement_confirmed(wording_version + 1);
                    let mut landing = refinement_landing;
                    landing.write().committed(Landing::Wording {
                        past: Some(wording_version),
                    });
                    generation.write().refinement_confirmed();
                    revision += 1;
                }
                Err(error) => {
                    let (message, conflict) = crate::wording_refinement::refinement_failure(&error);
                    if let Some(state) = refinement.write().as_mut() {
                        state.pending = false;
                        state.conflicted = conflict;
                        state.unknown = message == Msg::RefinementUnknown;
                        state.error = Some(RefinementNote {
                            message,
                            warning: false,
                        });
                        if conflict {
                            state.retry = None;
                        }
                    }
                }
            }
        });
    });
    crate::work_mode::use_held_input(move || {
        held_by_agreement(&officialization.read(), refinement.read().as_ref())
    });
    AgreementForms {
        propose,
        revise,
        statement,
        refinement,
        refinement_generation,
        refinement_landing,
        officialization,
        refinement_reload,
        generation,
        send_official,
        send_refinement,
    }
}

impl AgreementForms {
    /// Sends the officialization request (a retained one confirms an unknown
    /// outcome); the frame sends it, so the answer settles the state whether
    /// or not the screen is there.
    pub(crate) fn officialize(self, request: OfficializeDecisionWire) {
        self.send_official.call(request);
    }

    /// Sends the refinement's request.
    pub(crate) fn submit_refinement(self, request: AgreementCommandWire) {
        self.send_refinement.call(request);
    }

    /// An explicit read again, seen by the frame whether or not a screen shows
    /// the forms: a conflicted proposal becomes the revision when the read
    /// holds a decision, the other conflicted drafts are kept or discarded as
    /// their kind says, and a conflicted refinement is compared with the
    /// current decision.
    pub(crate) fn observe_reload(self, generation: u64, agreement: &TopicAgreementWire) {
        let propose = self.propose.slot(Uuid::nil());
        let revise = self.revise.slot(Uuid::nil());
        let (mut propose_model, mut revise_model) = (propose.model, revise.model);
        let moved = {
            let mut propose_write = propose_model.write();
            let mut revise_write = revise_model.write();
            observe_wording_reload(
                &mut propose_write,
                &mut revise_write,
                agreement.decision.is_some(),
                generation,
            )
        };
        if moved {
            let mut on_demand = propose.on_demand;
            on_demand.write().closed();
        }
        self.statement.observe_reload(generation);
        let mut applied = self.refinement_reload;
        if *applied.peek() != Some(generation) {
            let seen = applied.replace(Some(generation));
            let mut refinement = self.refinement;
            if seen.is_some() {
                if let (Some(state), Some(decision)) =
                    (refinement.write().as_mut(), &agreement.decision)
                {
                    if state.conflicted {
                        state.base =
                            RefinementBase::from_decision(agreement.topic_version, decision);
                        state.retry = None;
                        state.error = None;
                        state.issues = Issues::none();
                        state.conflicted = false;
                    }
                }
            }
        }
    }

    /// What a coded refusal of the topic does: nothing protected stays. A
    /// request still in flight belongs to the generation before, and its late
    /// answer settles nothing.
    pub(crate) fn reset(self) {
        self.propose.reset();
        self.revise.reset();
        self.statement.reset();
        let (mut refinement, mut officialization, mut landing) = (
            self.refinement,
            self.officialization,
            self.refinement_landing,
        );
        refinement.set(None);
        let away = officialization.peek().away;
        officialization.set(OfficializationState {
            away,
            ..OfficializationState::default()
        });
        let away = landing.peek().away;
        landing.set(OnDemand {
            away,
            ..OnDemand::default()
        });
        let mut generation = self.generation;
        generation.write().reset();
        let mut editor = self.refinement_generation;
        editor += 1;
        let mut applied = self.refinement_reload;
        applied.set(None);
    }
}

// ── The forms as drawn ────────────────────────────────────────────────────

/// The premises a wording may link: the claims of the topic with their states,
/// in recorded order, the checked ones marked.
#[component]
fn PremiseChoices(
    base: String,
    candidates: Vec<PremiseCandidateWire>,
    selected: Vec<Uuid>,
    error: Option<String>,
    #[props(default)] ontoggle: EventHandler<(Uuid, bool)>,
) -> Element {
    let t = use_text();
    rsx! {
        ChoiceGroup {
            id: "{base}-premises",
            legend: t.get(Msg::PremisesLegend).into_owned(),
            hint: t.get(Msg::PremiseHelp).into_owned(),
            error,
            if candidates.is_empty() {
                p { "{t.get(Msg::NoClaimsToLink)}" }
            }
            for (index, candidate) in candidates.iter().enumerate() {
                {
                    let claim_id = candidate.claim_id;
                    rsx! {
                        CheckOption {
                            key: "{claim_id}",
                            id: "{base}-premise-{index}",
                            label: t.get(Msg::PremiseCandidate { state: candidate.state.clone(), claim: candidate.claim.clone() }).into_owned(),
                            checked: selected.contains(&claim_id),
                            onchange: move |event: FormEvent| ontoggle.call((claim_id, event.checked())),
                        }
                    }
                }
            }
        }
    }
}

/// The wording form as drawn, for a proposal (`revision = false`) or a revision.
#[component]
pub(crate) fn WordingFormView(
    base: String,
    revision: bool,
    candidates: Vec<PremiseCandidateWire>,
    draft: WordingDraft,
    issues: Issues<WordingField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<WordingEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: WordingField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let id = |field: WordingField| ProposeWordingSpec::field_id(field, &base);
    let (name, submit) = if revision {
        (Msg::ReviseWordingFormName, Msg::ReviseWordingSubmit)
    } else {
        (Msg::ProposeWordingFormName, Msg::ProposeWordingSubmit)
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(name).into_owned(),
            submit: t.get(submit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            InputControl {
                id: id(WordingField::Wording),
                label: t.get(Msg::DecisionWordingLabel).into_owned(),
                multiline: true,
                value: Some(draft.wording.clone()),
                error: error(WordingField::Wording),
                oninput: move |event: FormEvent| onedit.call(WordingEdit::Wording(event.value())),
            }
            InputControl {
                id: id(WordingField::Conditions),
                label: t.get(Msg::ConditionsLabel).into_owned(),
                multiline: true,
                value: Some(draft.conditions.clone()),
                oninput: move |event: FormEvent| onedit.call(WordingEdit::Conditions(event.value())),
            }
            InputControl {
                id: id(WordingField::Uncertainty),
                label: t.get(Msg::KnownUncertaintyLabel).into_owned(),
                multiline: true,
                value: Some(draft.uncertainty.clone()),
                oninput: move |event: FormEvent| onedit.call(WordingEdit::Uncertainty(event.value())),
            }
            PremiseChoices {
                base: base.clone(),
                candidates,
                selected: draft.premises.clone(),
                error: error(WordingField::Premises),
                ontoggle: move |(claim_id, checked)| onedit.call(WordingEdit::Premise { claim_id, checked }),
            }
            if revision {
                InputControl {
                    id: id(WordingField::Reason),
                    label: t.get(Msg::ReasonForRevisionLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.reason.clone()),
                    error: error(WordingField::Reason),
                    oninput: move |event: FormEvent| onedit.call(WordingEdit::Reason(event.value())),
                }
            }
        }
    }
}

/// The "Propose a decision wording" form on the frame's state. It is offered
/// while there is no decision; a proposal whose outcome is unknown, or one the
/// member wrote that is still there, keeps it in view whatever the read says.
#[component]
pub(crate) fn ProposeWordingForm(
    wire: Rc<TopicAgreementWire>,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = "propose-wording".to_owned();
    let form = use_form(
        frame.agreement_forms.propose,
        Uuid::nil(),
        wire.topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = WordingCtx { data: wire.clone() };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let offered = proposal_offered(
        wire.viewer_related,
        wire.decision.is_some(),
        &form.slot.model.read(),
    );
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx, WordingCtx { data: wire.clone() });
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::ProposeWordingOpen,
            outcome: Msg::WordingProposed,
            offered,
            on_demand,
            data: reads,
            WordingFormView {
                base,
                revision: false,
                candidates: wire.premise_candidates.clone(),
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| submitting.submit(&submit_ctx),
            }
        }
    }
}

/// The "Revise the wording" form on the frame's state: offered to a related
/// member while there is a decision, and while a revision's outcome is unknown.
#[component]
pub(crate) fn ReviseWordingForm(
    wire: Rc<TopicAgreementWire>,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = "revise-wording".to_owned();
    let form = use_form(
        frame.agreement_forms.revise,
        Uuid::nil(),
        wire.topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = WordingCtx { data: wire.clone() };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let offered = crate::form::action_offered(
        wire.viewer_related && wire.decision.is_some(),
        &form.slot.model.read(),
    );
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx, WordingCtx { data: wire.clone() });
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::ReviseWordingOpen,
            outcome: Msg::WordingRevised,
            offered,
            on_demand,
            data: reads,
            WordingFormView {
                base,
                revision: true,
                candidates: wire.premise_candidates.clone(),
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| submitting.submit(&submit_ctx),
            }
        }
    }
}

/// What the viewer's `Agree` needs first (12.25), said in the statement form
/// before anything is submitted. The server decides (it refuses an `Agree`
/// without the viewer's aligned understanding check at the topic's current
/// version); this only says so in advance. `Dissent` and `Hold` need nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgreeNeeds {
    /// The viewer's understanding check, aligned at `version`.
    CheckFirst { version: u64 },
    /// The same, but there is nothing to check understanding against yet: a
    /// key question comes first.
    KeyQuestionFirst { version: u64 },
}

impl AgreeNeeds {
    /// What `Agree` needs of the viewer at the agreement read's version:
    /// nothing while the viewer's own understanding is aligned at it (the
    /// understanding read's latest check, else the agreement read's own row).
    pub(crate) fn of(
        agreement: &TopicAgreementWire,
        understanding: Option<&TopicUnderstandingWire>,
    ) -> Option<Self> {
        let version = agreement.topic_version;
        let check = understanding.and_then(|data| data.my_checks.first());
        let own = match agreement
            .related_members
            .iter()
            .find(|member| member.is_viewer)
        {
            Some(member) => own_understanding(check, &member.understanding, version),
            None => own_understanding(check, &DecisionUnderstandingWire::NoneYet, version),
        };
        if matches!(own, UnderstandingState::Aligned { .. }) {
            return None;
        }
        Some(if understanding.is_some_and(check_blocked) {
            Self::KeyQuestionFirst { version }
        } else {
            Self::CheckFirst { version }
        })
    }

    /// The sentence under `Statement`, and the reason a chosen `Agree` is not
    /// sent.
    pub(crate) fn sentence(self) -> Msg {
        match self {
            Self::CheckFirst { version } => Msg::AgreeNeedsAlignment { version },
            Self::KeyQuestionFirst { version } => Msg::AgreeNeedsKeyQuestion { version },
        }
    }

    /// The one step's link.
    pub(crate) fn link(self) -> Msg {
        match self {
            Self::CheckFirst { version } => Msg::AgreeCheckLink { version },
            Self::KeyQuestionFirst { .. } => Msg::AddKeyQuestionOpen,
        }
    }

    /// The understanding area's form that step opens.
    pub(crate) fn step(self) -> UnderstandingStep {
        match self {
            Self::CheckFirst { .. } => UnderstandingStep::Check,
            Self::KeyQuestionFirst { .. } => UnderstandingStep::KeyQuestion,
        }
    }
}

/// The statement form as drawn. With `agree_needs` the sentence of what
/// `Agree` needs stays under `Statement` (its description) with the link to
/// that one step, and while `Agree` is chosen the submit button is blocked
/// with it as the adjacent reason and sends nothing; `Dissent` and `Hold`
/// are never blocked.
#[component]
pub(crate) fn StatementFormView(
    base: String,
    draft: StatementDraft,
    issues: Issues<StatementField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] agree_needs: Option<AgreeNeeds>,
    /// The topic the step's link leads into (always given: a missing one
    /// would draw a link into no topic).
    topic_id: Uuid,
    #[props(default)] onedit: EventHandler<StatementEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: StatementField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let needs = agree_needs.map(|needs| t.get(needs.sentence()).into_owned());
    let agree_blocked = needs
        .clone()
        .filter(|_| draft.position == crate::machine_text::STATEMENT_AGREE);
    {
        let machine_reason_only_me = crate::machine_text::REASON_ONLY_ME;
        let machine_reason_related_members = crate::machine_text::REASON_RELATED_MEMBERS;
        let machine_statement_agree = crate::machine_text::STATEMENT_AGREE;
        let machine_statement_dissent = crate::machine_text::STATEMENT_DISSENT;
        let machine_statement_hold = crate::machine_text::STATEMENT_HOLD;
        rsx! {
            FormShell {
                base: base.clone(),
                name: t.get(Msg::RecordStatementFormName).into_owned(),
                submit: t.get(Msg::RecordStatementSubmit).into_owned(),
                working: t.get(Msg::FormSubmitting).into_owned(),
                busy,
                status,
                blocked_reason: agree_blocked,
                onsubmit,
                SelectControl {
                    id: StatementSpec::field_id(StatementField::Position, &base),
                    label: t.get(Msg::StatementLabel).into_owned(),
                    options: vec![
                        (machine_statement_agree.to_owned(), t.get(Msg::PositionAgree).into_owned()),
                        (machine_statement_dissent.to_owned(), t.get(Msg::PositionDissent).into_owned()),
                        (machine_statement_hold.to_owned(), t.get(Msg::PositionHold).into_owned()),
                    ],
                    value: draft.position.clone(),
                    placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                    hint: needs,
                    error: error(StatementField::Position),
                    onchange: move |event: FormEvent| onedit.call(StatementEdit::Position(event.value())),
                }
                if let Some(step) = agree_needs {
                    UnderstandingStepLink {
                        id: "{base}-agree-step",
                        topic_id,
                        step: step.step(),
                        "{t.get(step.link())}"
                    }
                }
                InputControl {
                    id: StatementSpec::field_id(StatementField::Reason, &base),
                    label: t.get(Msg::ReasonLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.reason.clone()),
                    error: error(StatementField::Reason),
                    oninput: move |event: FormEvent| onedit.call(StatementEdit::Reason(event.value())),
                }
                SelectControl {
                    id: StatementSpec::field_id(StatementField::Audience, &base),
                    label: t.get(Msg::ReasonVisibilityLabel).into_owned(),
                    options: vec![
                        (machine_reason_only_me.to_owned(), t.get(Msg::AudienceOnlyMe).into_owned()),
                        (machine_reason_related_members.to_owned(), t.get(Msg::ReasonRelatedMembers).into_owned()),
                    ],
                    value: draft.audience.clone(),
                    placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                    error: error(StatementField::Audience),
                    onchange: move |event: FormEvent| onedit.call(StatementEdit::Audience(event.value())),
                }
            }
        }
    }
}

/// The "Record your statement" form on the frame's state: offered to a related
/// member while there is a decision, and while a statement's outcome is
/// unknown. What `Agree` needs is read from the frame's understanding and
/// agreement reads.
#[component]
pub(crate) fn StatementForm(
    wire: Rc<TopicAgreementWire>,
    decision: DecisionWordingWire,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = "record-statement".to_owned();
    let form = use_form(
        frame.agreement_forms.statement,
        Uuid::nil(),
        wire.topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = StatementCtx {
        topic_version: wire.topic_version,
        wording_version: decision.wording_version,
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let offered = crate::form::action_offered(wire.viewer_related, &form.slot.model.read());
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    let agree_needs = AgreeNeeds::of(&wire, reads.understanding.as_deref());
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::RecordStatementOpen,
            outcome: Msg::StatementRecorded,
            offered,
            on_demand,
            data: reads,
            StatementFormView {
                base,
                draft,
                issues,
                status,
                busy,
                agree_needs,
                topic_id: wire.topic_id,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| submitting.submit(&submit_ctx),
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests {
    use super::*;

    use crate::form::Submission;
    use crate::member_states::tests::{agreement, decision, member};
    use ideapot_wire::UiLocale;

    #[test]
    fn held_agreement_counts_changed_refinement_and_unconfirmed_requests() {
        use crate::wording_refinement::RefinementBase;
        use crate::work_mode::Held;
        let mut official = OfficializationState::default();
        assert_eq!(held_by_agreement(&official, None), Held::default());
        let mut editor = Refinement::start(RefinementBase::from_decision(1, &decision()));
        assert_eq!(held_by_agreement(&official, Some(&editor)), Held::default());
        editor.reason = "Member change".into();
        assert_eq!(
            held_by_agreement(&official, Some(&editor)),
            Held {
                unsent: 1,
                unconfirmed: 0
            }
        );
        for unknown in [false, true] {
            official = OfficializationState::default();
            editor.pending = !unknown;
            editor.unknown = unknown;
            assert_eq!(
                held_by_agreement(&official, Some(&editor)),
                Held {
                    unsent: 0,
                    unconfirmed: 1
                }
            );
            official.pending = !unknown;
            official.unknown = unknown;
            assert_eq!(
                held_by_agreement(&official, Some(&editor)),
                Held {
                    unsent: 0,
                    unconfirmed: 2
                }
            );
        }
    }

    const TOPIC: Uuid = Uuid::from_u128(100);

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn candidate(n: u128) -> PremiseCandidateWire {
        PremiseCandidateWire {
            claim_id: id(n),
            claim: format!("Claim {n}"),
            state: "Conditional assumption".into(),
        }
    }

    /// An agreement read at `topic_version`, with or without a decision (its
    /// wording version 1) and the candidates for premises 11, 12, 13.
    fn read(topic_version: u64, with_decision: bool) -> WordingCtx {
        let mut data = agreement(vec![member("owner", true), member("observer", false)]);
        data.topic_version = topic_version;
        data.viewer_related = true;
        data.premise_candidates = vec![candidate(11), candidate(12), candidate(13)];
        if with_decision {
            let mut current = decision();
            current.topic_version = topic_version;
            data.decision = Some(current);
        }
        WordingCtx {
            data: Rc::new(data),
        }
    }

    fn lost() -> ServerFnError {
        ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
    }

    fn sent<S: FormSpec>(model: &mut FormModel<S>) -> S::Request {
        match model.submit(TOPIC) {
            Submission::Send(request) => *request,
            _ => panic!("expected a request"),
        }
    }

    fn fields(issues: &Issues<WordingField>) -> Vec<WordingField> {
        [
            WordingField::Wording,
            WordingField::Conditions,
            WordingField::Uncertainty,
            WordingField::Premises,
            WordingField::Reason,
        ]
        .into_iter()
        .filter(|field| issues.message_of(*field).is_some())
        .collect()
    }

    // ── The rules ──

    #[test]
    fn overlapping_requests_do_not_drop_each_others_answers() {
        // Both requests are started in the same state.
        let mut generations = RequestGenerations::default();
        let (official, refinement) = (generations.official, generations.refinement);
        // The refinement is confirmed first: the officialization's answer
        // still settles (its pending line would stay forever otherwise).
        generations.refinement_confirmed();
        assert!(generations.official_current(official));
        assert!(!generations.refinement_current(refinement));
        // And the other way round.
        let mut generations = RequestGenerations::default();
        let (official, refinement) = (generations.official, generations.refinement);
        generations.official_confirmed();
        assert!(generations.refinement_current(refinement));
        assert!(!generations.official_current(official));
        // A reset drops both.
        let mut generations = RequestGenerations::default();
        let (official, refinement) = (generations.official, generations.refinement);
        generations.reset();
        assert!(!generations.official_current(official));
        assert!(!generations.refinement_current(refinement));
    }

    #[test]
    fn wording_validation_names_wording_and_reason() {
        let blank = WordingDraft::default();
        // A proposal needs the wording; a revision its reason too, in screen order.
        assert_eq!(
            fields(&wording_validate(&blank, false)),
            [WordingField::Wording]
        );
        let revision = wording_validate(&blank, true);
        assert_eq!(
            fields(&revision),
            [WordingField::Wording, WordingField::Reason]
        );
        assert_eq!(
            revision.message_of(WordingField::Wording),
            Some(&Msg::WordingRequired)
        );
        assert_eq!(
            revision.message_of(WordingField::Reason),
            Some(&Msg::RevisionReasonRequired)
        );
        assert_eq!(
            revision.first().map(|issue| issue.field),
            Some(WordingField::Wording)
        );
        // Positive control: each alone is one problem, and blank means blank.
        let wording_only = WordingDraft {
            wording: "A decision".into(),
            reason: "  ".into(),
            ..WordingDraft::default()
        };
        assert_eq!(
            fields(&wording_validate(&wording_only, true)),
            [WordingField::Reason]
        );
        assert!(wording_validate(&wording_only, false).is_empty());
    }

    #[test]
    fn more_than_eight_premises_are_refused_on_the_group() {
        let order: Vec<Uuid> = (20..29).map(id).collect();
        let draft = |checked: usize| WordingDraft {
            wording: "A decision".into(),
            order: order.clone(),
            premises: order[..checked].to_vec(),
            ..WordingDraft::default()
        };
        assert!(wording_validate(&draft(8), false).is_empty());
        let nine = wording_validate(&draft(9), false);
        assert_eq!(fields(&nine), [WordingField::Premises]);
        assert_eq!(
            nine.message_of(WordingField::Premises),
            Some(&Msg::TooManyPremises)
        );
        // A premise that is no candidate any more is not counted, and the
        // request follows candidate order whatever the order of the clicks.
        let mut picked = draft(0);
        picked.order = vec![id(10), id(11), id(12)];
        picked.premises = vec![id(12), id(99), id(10)];
        assert_eq!(picked.requested_premises(), [id(10), id(12)]);
        let mut edited = WordingDraft {
            order: vec![id(10), id(11)],
            ..WordingDraft::default()
        };
        apply_wording_edit(
            &mut edited,
            WordingEdit::Premise {
                claim_id: id(11),
                checked: true,
            },
        );
        apply_wording_edit(
            &mut edited,
            WordingEdit::Premise {
                claim_id: id(10),
                checked: true,
            },
        );
        assert_eq!(edited.requested_premises(), [id(10), id(11)]);
        apply_wording_edit(
            &mut edited,
            WordingEdit::Premise {
                claim_id: id(10),
                checked: false,
            },
        );
        assert_eq!(edited.requested_premises(), [id(11)]);
    }

    fn statement_fields(issues: &Issues<StatementField>) -> Vec<StatementField> {
        [
            StatementField::Position,
            StatementField::Reason,
            StatementField::Audience,
        ]
        .into_iter()
        .filter(|field| issues.message_of(*field).is_some())
        .collect()
    }

    #[test]
    fn statement_validation_reports_every_issue_in_field_order() {
        let issues = statement_validate(&StatementDraft::default());
        assert_eq!(
            statement_fields(&issues),
            [
                StatementField::Position,
                StatementField::Reason,
                StatementField::Audience
            ]
        );
        assert_eq!(
            issues.first().map(|issue| issue.field),
            Some(StatementField::Position)
        );
        assert_eq!(issues.len(), 3);
        let mut draft = StatementDraft {
            position: crate::machine_text::STATEMENT_AGREE.into(),
            ..StatementDraft::default()
        };
        assert_eq!(
            statement_fields(&statement_validate(&draft)),
            [StatementField::Reason, StatementField::Audience]
        );
        draft.reason = "Because".into();
        draft.audience = crate::machine_text::REASON_ONLY_ME.into();
        assert!(statement_validate(&draft).is_empty());
    }

    // ── What is offered, and the draft across a conflict ──

    fn proposal_touched(model: &mut FormModel<ProposeWordingSpec>, ctx: &WordingCtx) {
        model.pin(ctx);
        model.edit(WordingEdit::Wording("My proposal".into()));
    }

    #[test]
    fn an_unconfirmed_proposal_stays_offered_after_a_decision_appears() {
        let no_decision = read(3, false);
        let mut model = FormModel::<ProposeWordingSpec>::default();
        // No decision: offered to a related member; not to anyone else.
        assert!(proposal_offered(true, false, &model));
        assert!(!proposal_offered(false, false, &model));
        // A decision exists and nothing was written: not offered.
        assert!(!proposal_offered(true, true, &model));
        // The first proposal is sent and its answer lost; the next read has a
        // decision (the proposal was recorded). The form that confirms it stays.
        proposal_touched(&mut model, &no_decision);
        let first = sent(&mut model);
        assert!(proposal_offered(true, true, &model), "in flight");
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        assert!(model.retry.unknown);
        assert!(proposal_offered(true, true, &model), "unknown outcome");
        assert!(proposal_offered(false, true, &model), "whoever sent it");
        // The same input confirms it with the same request; confirmed, it goes.
        assert_eq!(sent(&mut model), first);
        let generation = model.generation;
        let _ = model.settle(generation, Ok(id(1)));
        assert!(!proposal_offered(true, true, &model), "confirmed");
    }

    #[test]
    fn a_conflicted_proposal_moves_into_the_revision_on_read_again() {
        let no_decision = read(3, false);
        let mut propose = FormModel::<ProposeWordingSpec>::default();
        let mut revise = FormModel::<ReviseWordingSpec>::default();
        propose.observe_reload(0);
        revise.observe_reload(0);
        propose.pin(&no_decision);
        propose.edit(WordingEdit::Wording("Our proposal".into()));
        propose.edit(WordingEdit::Conditions("Only reversible".into()));
        propose.edit(WordingEdit::Uncertainty("Duration".into()));
        propose.edit(WordingEdit::Premise {
            claim_id: id(12),
            checked: true,
        });
        let _ = sent(&mut propose);
        // Another member proposed first: the server conflicts.
        let generation = propose.generation;
        let _ = propose.settle(
            generation,
            Err(crate::test_support::coded(
                ideapot_wire::MessageCodeWire::ContextChanged,
            )),
        );
        assert!(propose.retry.conflicted);
        // Read again: the read holds a decision (someone else's).
        assert!(observe_wording_reload(&mut propose, &mut revise, true, 1));
        // The text moved; the proposal is empty and the revision is the
        // member's own draft, pinned again at the next touch.
        assert_eq!(revise.draft.wording, "Our proposal");
        assert_eq!(revise.draft.conditions, "Only reversible");
        assert_eq!(revise.draft.uncertainty, "Duration");
        assert_eq!(revise.draft.premises, [id(12)]);
        assert_eq!(revise.draft.reason, "");
        assert_eq!(
            (revise.draft.topic_version, revise.draft.wording_version),
            (None, None)
        );
        assert!(!revise.following);
        assert_eq!(propose.draft, WordingDraft::default());
        assert!(!propose.retry.conflicted);
        // Pinned at the current versions, a reason alone sends it.
        let current = read(4, true);
        revise.pin(&current);
        revise.edit(WordingEdit::Reason("Mine differs".into()));
        let request = sent(&mut revise);
        match request.action {
            AgreementActionWire::ReviseDecision {
                topic_version,
                wording_version,
                wording,
                premises,
                ..
            } => {
                assert_eq!((topic_version, wording_version), (4, 1));
                assert_eq!(wording, "Our proposal");
                assert_eq!(premises, [id(12)]);
            }
            other => panic!("{other:?}"),
        }
        // Not moved: the revision was touched, the outcome is unknown, or the
        // read still has no decision.
        let blank_revise = || FormModel::<ReviseWordingSpec>::default();
        let conflicted_proposal = || {
            let mut model = FormModel::<ProposeWordingSpec>::default();
            model.observe_reload(0);
            proposal_touched(&mut model, &no_decision);
            let _ = sent(&mut model);
            let generation = model.generation;
            let _ = model.settle(
                generation,
                Err(crate::test_support::coded(
                    ideapot_wire::MessageCodeWire::ContextChanged,
                )),
            );
            model
        };
        let mut touched = blank_revise();
        touched.observe_reload(0);
        touched.pin(&current);
        touched.edit(WordingEdit::Reason("Already writing".into()));
        let mut proposal = conflicted_proposal();
        assert!(!observe_wording_reload(
            &mut proposal,
            &mut touched,
            true,
            1
        ));
        assert_eq!(proposal.draft.wording, "My proposal", "kept, form stays");
        assert_eq!(
            proposal.draft.topic_version, None,
            "pinned again at the next touch"
        );
        assert!(proposal_offered(true, true, &proposal));
        assert_eq!(touched.draft.reason, "Already writing");
        let mut untouched = blank_revise();
        untouched.observe_reload(0);
        let mut unknown = FormModel::<ProposeWordingSpec>::default();
        unknown.observe_reload(0);
        proposal_touched(&mut unknown, &no_decision);
        let _ = sent(&mut unknown);
        let generation = unknown.generation;
        let _ = unknown.settle(generation, Err(lost()));
        assert!(!observe_wording_reload(
            &mut unknown,
            &mut untouched,
            true,
            1
        ));
        assert!(unknown.retry.unknown && unknown.draft.wording == "My proposal");
        let mut still_none = conflicted_proposal();
        let mut fresh = blank_revise();
        fresh.observe_reload(0);
        assert!(!observe_wording_reload(
            &mut still_none,
            &mut fresh,
            false,
            1
        ));
        assert_eq!(still_none.draft.wording, "My proposal");
        assert!(fresh.following);
    }

    #[test]
    fn a_revision_draft_follows_the_current_wording_until_touched() {
        let mut model = FormModel::<ReviseWordingSpec>::default();
        let at_v1 = read(3, true);
        let shown = model.shown(&at_v1);
        assert_eq!(shown.wording, "Pilot");
        assert_eq!(
            (shown.topic_version, shown.wording_version),
            (Some(3), Some(1))
        );
        // The decision moves on while the member has not touched the form.
        let mut newer = read(5, true);
        {
            let data = Rc::make_mut(&mut newer.data);
            let current = data.decision.as_mut().unwrap();
            current.wording_version = 2;
            current.wording = "Pilot, second".into();
        }
        let shown = model.shown(&newer);
        assert_eq!(shown.wording, "Pilot, second");
        assert_eq!(
            (shown.topic_version, shown.wording_version),
            (Some(5), Some(2))
        );
        // The first touch pins what it was drafted against.
        model.pin(&newer);
        model.edit(WordingEdit::Reason("Because".into()));
        let after = read(6, true);
        assert_eq!(model.shown(&after).wording, "Pilot, second");
        assert_eq!(model.draft.wording_version, Some(2));
    }

    #[test]
    fn a_conflicted_wording_draft_is_kept_and_repinned() {
        let first = read(3, true);
        let mut model = FormModel::<ReviseWordingSpec>::default();
        model.observe_reload(0);
        model.pin(&first);
        model.edit(WordingEdit::Wording("My wording".into()));
        model.edit(WordingEdit::Reason("My reason".into()));
        let request = sent(&mut model);
        let generation = model.generation;
        let _ = model.settle(
            generation,
            Err(crate::test_support::coded(
                ideapot_wire::MessageCodeWire::ContextChanged,
            )),
        );
        model.observe_reload(1);
        assert_eq!(model.draft.wording, "My wording");
        assert_eq!(model.draft.reason, "My reason");
        assert_eq!(
            (model.draft.topic_version, model.draft.wording_version),
            (None, None)
        );
        // Someone else revised it meanwhile: the next touch pins version 2.
        let mut newer = read(5, true);
        Rc::make_mut(&mut newer.data)
            .decision
            .as_mut()
            .unwrap()
            .wording_version = 2;
        model.pin(&newer);
        let again = sent(&mut model);
        assert_ne!(again.command_id, request.command_id);
        assert!(matches!(
            again.action,
            AgreementActionWire::ReviseDecision {
                topic_version: 5,
                wording_version: 2,
                ..
            }
        ));

        // The statement is kept the same way.
        let mut statement = FormModel::<StatementSpec>::default();
        statement.observe_reload(0);
        let at_three = StatementCtx {
            topic_version: 3,
            wording_version: 1,
        };
        statement.pin(&at_three);
        statement.edit(StatementEdit::Position(
            crate::machine_text::STATEMENT_AGREE.into(),
        ));
        statement.edit(StatementEdit::Reason("Because".into()));
        statement.edit(StatementEdit::Audience(
            crate::machine_text::REASON_ONLY_ME.into(),
        ));
        let first = sent(&mut statement);
        let generation = statement.generation;
        let _ = statement.settle(
            generation,
            Err(crate::test_support::coded(
                ideapot_wire::MessageCodeWire::ContextChanged,
            )),
        );
        statement.observe_reload(1);
        assert_eq!(statement.draft.reason, "Because");
        statement.pin(&StatementCtx {
            topic_version: 4,
            wording_version: 2,
        });
        let second = sent(&mut statement);
        assert_ne!(second.command_id, first.command_id);
        assert!(matches!(
            second.action,
            AgreementActionWire::RecordDecisionStatement {
                topic_version: 4,
                wording_version: 2,
                ..
            }
        ));
    }

    #[test]
    fn an_unknown_statement_resubmits_the_same_request() {
        let mut model = FormModel::<StatementSpec>::default();
        let ctx = StatementCtx {
            topic_version: 3,
            wording_version: 1,
        };
        model.pin(&ctx);
        model.edit(StatementEdit::Position(
            crate::machine_text::STATEMENT_HOLD.into(),
        ));
        model.edit(StatementEdit::Reason("Not yet".into()));
        model.edit(StatementEdit::Audience(
            crate::machine_text::REASON_RELATED_MEMBERS.into(),
        ));
        let first = sent(&mut model);
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        model.edit(StatementEdit::Reason("Not yet, really".into()));
        assert!(matches!(model.submit(TOPIC), Submission::Edited));
        assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
        model.edit(StatementEdit::Reason("Not yet".into()));
        assert_eq!(sent(&mut model), first);
    }

    // ── The officialization the frame sends ──

    fn request(topic_version: u64) -> OfficializeDecisionWire {
        OfficializeDecisionWire {
            command_id: id(77),
            topic_id: TOPIC,
            topic_version,
            wording_version: 1,
        }
    }

    #[test]
    fn a_confirmed_officialization_takes_the_focus_once_and_only_while_the_screen_is_there() {
        let mut state = OfficializationState::default();
        state.begin(request(3));
        assert!(state.pending && state.retry.is_some() && state.success.is_none());
        state.confirmed(2);
        assert_eq!(state.success, Some(2));
        assert!(state.retry.is_none() && !state.pending && !state.unknown);
        assert!(state.focus_pending);
        state.focus_applied();
        assert!(!state.focus_pending);
        // The screen was left while the request was in flight: it settles,
        // but nothing is said or landed on, then or on return.
        let mut away = OfficializationState::default();
        away.begin(request(3));
        away.left();
        away.confirmed(2);
        away.refinement_confirmed(3);
        assert!(away.retry.is_none() && !away.pending);
        assert_eq!((away.success, away.refinement_success), (None, None));
        assert!(
            !away.focus_pending,
            "an answer that comes while away pulls nothing"
        );
        away.returned();
        assert_eq!((away.success, away.refinement_success), (None, None));
        assert!(!away.focus_pending, "coming back later does not either");
        // A new request clears what an earlier one told.
        away.refinement_success = Some(3);
        away.begin(request(3));
        assert_eq!((away.success, away.refinement_success), (None, None));
    }

    #[test]
    fn an_officialization_sentence_ends_on_leaving_and_when_the_topic_moves_past_it() {
        let mut state = OfficializationState::default();
        state.begin(request(3));
        state.confirmed(2);
        assert_eq!(state.success_shown(Some(3)), Some(2));
        // An older or a newer official record is not this confirmation's.
        state.landed(1, 3);
        state.landed(3, 3);
        assert_eq!(state.success_at, None);
        // The record it made counts, with the version it carries, once.
        state.landed(2, 4);
        state.landed(2, 6);
        assert_eq!(state.success_at, Some(4));
        assert_eq!(state.success_shown(Some(3)), Some(2));
        assert_eq!(state.success_shown(Some(4)), Some(2));
        assert_eq!(state.success_shown(None), Some(2));
        assert_eq!(state.success_shown(Some(5)), None);
        // Officialized at v4 while the first refreshed read is already at v5
        // (another member's change): the receipt is v4's and is not shown.
        let mut late = OfficializationState::default();
        late.begin(request(4));
        late.confirmed(2);
        late.landed(2, 4);
        assert_eq!(late.success_shown(Some(5)), None);
        // Leaving ends it; a failure and its retained request stay.
        let mut leaving = OfficializationState::default();
        leaving.begin(request(3));
        leaving.failed(officialization_failure(&lost()));
        leaving.confirmed(2);
        leaving.refinement_confirmed(3);
        assert_eq!(
            (leaving.success, leaving.refinement_success),
            (Some(2), Some(3))
        );
        leaving.left();
        leaving.returned();
        assert_eq!((leaving.success, leaving.refinement_success), (None, None));
        let mut unknown = OfficializationState::default();
        unknown.begin(request(3));
        unknown.failed(officialization_failure(&lost()));
        unknown.left();
        unknown.returned();
        assert!(unknown.unknown && unknown.retry.is_some());
        assert_eq!(unknown.error, Some(Msg::OfficializationUnknown));
    }

    #[test]
    fn a_failed_officialization_is_told_in_its_own_sentence_and_an_unknown_one_keeps_its_request() {
        let mut state = OfficializationState::default();
        state.begin(request(3));
        state.failed(officialization_failure(&lost()));
        assert!(state.unknown && state.retry.is_some() && !state.pending);
        assert_eq!(state.error, Some(Msg::OfficializationUnknown));
        let english = |msg: Msg| Text::new(UiLocale::En).get(msg).into_owned();
        let unknown = "Outcome unknown: officialization may or may not have been recorded. Officialize again to confirm; the same request is reused.";
        for (error, expected) in [
            (
                crate::test_support::coded(MessageCodeWire::ContextChanged),
                "Officialization was not recorded: the topic, the wording or the statements changed. Reload the decision and preview again.",
            ),
            (crate::test_support::coded(MessageCodeWire::OfficializeNeedsAgreement), "Officialization was not recorded: every related member must explicitly agree on this wording at the current topic version."),
            (crate::test_support::coded(MessageCodeWire::AlreadyOfficial), "This wording is already official at the current topic version."),
            (crate::test_support::coded(MessageCodeWire::OfficializeOnlyRelated), "Only related members can officialize this decision."),
            (crate::test_support::coded(MessageCodeWire::NotFound), "Topic unavailable"),
            (crate::test_support::coded(MessageCodeWire::Unavailable), unknown),
            (crate::test_support::coded(MessageCodeWire::Denied), unknown),
            // A bare message is never read as a refusal.
            (ServerFnError::new("not found"), unknown),
        ] {
            assert_eq!(
                english(officialization_failure(&error)),
                expected,
                "{error:?}"
            );
        }
        let mut refused = OfficializationState::default();
        refused.begin(request(3));
        refused.failed(Msg::OfficializationAlready);
        assert!(
            !refused.unknown,
            "a known refusal is not an unknown outcome"
        );
    }

    // ── The forms as drawn ──

    use crate::form::FormStatus;
    use crate::i18n::Text;

    fn render<P: Clone + PartialEq + 'static>(root: fn(P) -> Element, props: P) -> String {
        let mut vdom = VirtualDom::new_with_props(root, props);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[derive(Clone, PartialEq)]
    struct WordingShown {
        revision: bool,
        draft: WordingDraft,
        issues: Vec<Issue<WordingField>>,
        locale: UiLocale,
    }

    #[component]
    fn WordingHarness(shown: WordingShown) -> Element {
        use_context_provider(|| shown.locale);
        rsx! {
            WordingFormView {
                base: if shown.revision { "revise-wording" } else { "propose-wording" },
                revision: shown.revision,
                candidates: vec![candidate(11), candidate(12)],
                draft: shown.draft.clone(),
                issues: Issues::new(shown.issues.clone()),
                status: None,
                busy: false,
            }
        }
    }

    fn wording_html(
        revision: bool,
        draft: WordingDraft,
        issues: Vec<Issue<WordingField>>,
    ) -> String {
        render(
            WordingHarness,
            WordingHarnessProps {
                shown: WordingShown {
                    revision,
                    draft,
                    issues,
                    locale: UiLocale::En,
                },
            },
        )
    }

    #[test]
    fn premise_choices_label_candidates_and_precheck_current_premises() {
        let draft = WordingDraft {
            premises: vec![id(12)],
            ..WordingDraft::default()
        };
        let html = wording_html(false, draft, vec![]);
        assert!(html.contains("Premises (optional)</legend>"), "{html}");
        assert!(html.contains("Link the claims this wording depends on. If a linked claim, a claim it depends on, or a source they cite changes, the decision is marked for review."), "{html}");
        assert_eq!(html.matches("type=\"checkbox\"").count(), 2);
        assert_eq!(html.matches("checked").count(), 1, "{html}");
        assert!(html.find("checked").unwrap() > html.find("Claim 11").unwrap());
        assert!(
            html.contains("Conditional assumption: “Claim 12”"),
            "{html}"
        );
        assert!(
            !html.contains(&id(11).to_string()),
            "ids are never shown: {html}"
        );
        // Positive control: no candidates says so and draws no checkbox.
        #[component]
        fn Empty() -> Element {
            rsx! {
                WordingFormView {
                    base: "propose-wording",
                    revision: false,
                    candidates: vec![],
                    draft: WordingDraft::default(),
                    issues: Issues::none(),
                    status: None,
                    busy: false,
                }
            }
        }
        let mut vdom = VirtualDom::new(Empty);
        vdom.rebuild_in_place();
        let empty = dioxus_ssr::render(&vdom);
        assert!(empty.contains("No claims to link yet."), "{empty}");
        assert!(!empty.contains("checkbox"), "{empty}");
    }

    fn linked(html: &str, id: &str, message: &str) -> bool {
        let message = message
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('\'', "&#39;");
        let Some(at) = html.find(&format!("id=\"{id}\"")) else {
            return false;
        };
        let control = &html[at..];
        let control = &control[..control.find('>').unwrap_or(control.len())];
        control.contains("aria-invalid=\"true\"")
            && control.contains(&format!("{id}-error"))
            && html.contains(&format!("id=\"{id}-error\""))
            && html.contains(&message)
    }

    #[derive(Clone, PartialEq)]
    struct StatementShown {
        issues: Vec<Issue<StatementField>>,
        locale: UiLocale,
    }

    #[component]
    fn StatementHarness(shown: StatementShown) -> Element {
        use_context_provider(|| shown.locale);
        rsx! {
            StatementFormView {
                base: "record-statement",
                draft: StatementDraft::default(),
                issues: Issues::new(shown.issues.clone()),
                status: None,
                busy: false,
                topic_id: TOPIC,
            }
        }
    }

    fn statement_html(issues: Vec<Issue<StatementField>>, locale: UiLocale) -> String {
        render(
            StatementHarness,
            StatementHarnessProps {
                shown: StatementShown { issues, locale },
            },
        )
    }

    /// For each rendered form that maps `code`: whether it shows its sentence
    /// on the field's control. `None` where the form does not map it.
    fn linked_per_form(code: MessageCodeWire) -> [Option<bool>; 3] {
        let refusal = crate::test_support::refusal(code);
        let message = crate::test_support::said(code);
        let wording = |revision: bool| {
            let field = if revision {
                ReviseWordingSpec::server_field(refusal)
            } else {
                ProposeWordingSpec::server_field(refusal)
            }?;
            let base = if revision {
                "revise-wording"
            } else {
                "propose-wording"
            };
            let html = wording_html(
                revision,
                WordingDraft::default(),
                vec![Issue {
                    field,
                    message: Msg::Refused(refusal),
                }],
            );
            let control = if revision {
                ReviseWordingSpec::field_id(field, base)
            } else {
                ProposeWordingSpec::field_id(field, base)
            };
            Some(linked(&html, &control, &message))
        };
        let statement = StatementSpec::server_field(refusal).map(|field| {
            let html = statement_html(
                vec![Issue {
                    field,
                    message: Msg::Refused(refusal),
                }],
                UiLocale::En,
            );
            linked(
                &html,
                &StatementSpec::field_id(field, "record-statement"),
                &message,
            )
        });
        [wording(false), wording(true), statement]
    }

    /// Whether the refusal of `code` shows on every rendered S-08 form that
    /// maps it, and on at least one.
    pub(crate) fn server_code_is_linked(code: MessageCodeWire) -> bool {
        let found = linked_per_form(code);
        found.iter().flatten().any(|linked| *linked) && found.iter().flatten().all(|linked| *linked)
    }

    /// A refusal and the field the proposal, the revision and the statement
    /// form put it on (`None`: that form does not map it).
    struct Mapping {
        code: MessageCodeWire,
        proposal: Option<WordingField>,
        revision: Option<WordingField>,
        statement: Option<StatementField>,
    }

    /// Every refusal an S-08 form maps.
    fn expected_mappings() -> [Mapping; 6] {
        use ideapot_wire::RefusalFieldWire as F;
        let row = |code, proposal, revision, statement| Mapping {
            code,
            proposal,
            revision,
            statement,
        };
        let wording = Some(WordingField::Wording);
        let premises = Some(WordingField::Premises);
        [
            row(
                MessageCodeWire::Required {
                    field: F::DecisionWording,
                },
                wording,
                wording,
                None,
            ),
            row(MessageCodeWire::TooManyPremises, premises, premises, None),
            row(
                MessageCodeWire::Required {
                    field: F::RevisionReason,
                },
                None,
                Some(WordingField::Reason),
                None,
            ),
            row(
                MessageCodeWire::Required {
                    field: F::AlignmentReason,
                },
                None,
                None,
                Some(StatementField::Reason),
            ),
            row(
                MessageCodeWire::Choose {
                    field: F::StatementPosition,
                },
                None,
                None,
                Some(StatementField::Position),
            ),
            row(
                MessageCodeWire::Choose {
                    field: F::ReasonVisibility,
                },
                None,
                None,
                Some(StatementField::Audience),
            ),
        ]
    }

    #[test]
    fn every_mapped_decision_refusal_is_linked_on_each_rendered_form() {
        for Mapping {
            code,
            proposal,
            revision,
            statement,
        } in expected_mappings()
        {
            let refusal = crate::test_support::refusal(code);
            assert_eq!(
                ProposeWordingSpec::server_field(refusal),
                proposal,
                "proposal: {code:?}"
            );
            assert_eq!(
                ReviseWordingSpec::server_field(refusal),
                revision,
                "revision: {code:?}"
            );
            assert_eq!(
                StatementSpec::server_field(refusal),
                statement,
                "statement: {code:?}"
            );
            assert_eq!(
                linked_per_form(code),
                [
                    proposal.map(|_| true),
                    revision.map(|_| true),
                    statement.map(|_| true)
                ],
                "{code:?}"
            );
        }
        // Completeness against the closed codes: no other code reaches a form.
        for code in MessageCodeWire::SAMPLES {
            if expected_mappings().iter().any(|row| row.code == *code) {
                continue;
            }
            let found = linked_per_form(*code);
            // The other forms' fields are not drawn here, whatever the code.
            assert!(
                found.iter().flatten().all(|linked| *linked),
                "{code:?}: {found:?}"
            );
        }
        // Negative controls: a control without the problem is not linked, and
        // refusals of other forms' fields are tied to nothing.
        let without = statement_html(vec![], UiLocale::En);
        assert!(!linked(
            &without,
            "record-statement-reason",
            &crate::test_support::said(MessageCodeWire::Required {
                field: ideapot_wire::RefusalFieldWire::AlignmentReason
            })
        ));
        assert!(!server_code_is_linked(MessageCodeWire::Required {
            field: ideapot_wire::RefusalFieldWire::KeyQuestion
        }));
        assert!(!server_code_is_linked(MessageCodeWire::Required {
            field: ideapot_wire::RefusalFieldWire::ClaimBody
        }));
    }

    #[test]
    fn the_wording_and_statement_forms_with_problems_name_each_field_and_render_korean() {
        let issues = wording_validate(&WordingDraft::default(), true).into_vec();
        let html = wording_html(true, WordingDraft::default(), issues.clone());
        for (field, message) in [
            ("revise-wording-wording", "Decision wording is required"),
            ("revise-wording-reason", "Reason for revision is required"),
        ] {
            assert!(linked(&html, field, message), "{field}: {html}");
        }
        let order = [
            html.find("Decision wording is required").unwrap(),
            html.find("Reason for revision is required").unwrap(),
        ];
        assert!(order[0] < order[1]);
        let issues = statement_validate(&StatementDraft::default()).into_vec();
        let html = statement_html(issues.clone(), UiLocale::En);
        for (field, message) in [
            ("record-statement-position", "Choose a position"),
            ("record-statement-reason", "Reason is required"),
            (
                "record-statement-audience",
                "Choose who can see your reason",
            ),
        ] {
            assert!(linked(&html, field, message), "{field}: {html}");
        }
        // Korean: the problems, the labels and the options; the tokens stay.
        let ko = statement_html(issues, UiLocale::Ko);
        for text in [
            "입장을 고르세요",
            "이유를 입력하세요",
            "이유를 볼 수 있는 사람을 고르세요",
            "이 결정에 대한 표명",
            "이유 공개 범위",
            "동의",
            "보류",
        ] {
            assert!(ko.contains(text), "{text}: {ko}");
        }
        for token in [
            "value=\"Agree\"",
            "value=\"Dissent\"",
            "value=\"Hold\"",
            "value=\"Holder\"",
            "value=\"RelatedMembers\"",
        ] {
            assert!(ko.contains(token), "{token}: {ko}");
        }
        for english in [
            "Choose a position",
            "Reason visibility",
            "Statement on this decision",
        ] {
            assert!(!ko.contains(english), "{english}: {ko}");
        }
        let issues = wording_validate(&WordingDraft::default(), true).into_vec();
        let ko = render(
            WordingHarness,
            WordingHarnessProps {
                shown: WordingShown {
                    revision: true,
                    draft: WordingDraft::default(),
                    issues,
                    locale: UiLocale::Ko,
                },
            },
        );
        for text in [
            "결정 문구를 입력하세요",
            "수정 이유를 입력하세요",
            "전제(선택)",
        ] {
            assert!(ko.contains(text), "{text}: {ko}");
        }
    }

    // ── What Agree needs, before submit (12.25) ───────────────────────────

    #[derive(Clone, PartialEq)]
    struct AgreeShown {
        position: &'static str,
        needs: Option<AgreeNeeds>,
        locale: UiLocale,
    }

    #[component]
    fn AgreeHarness(shown: AgreeShown) -> Element {
        use_context_provider(|| shown.locale);
        rsx! {
            StatementFormView {
                base: "record-statement",
                draft: StatementDraft {
                    position: shown.position.into(),
                    ..StatementDraft::default()
                },
                issues: Issues::none(),
                status: None,
                busy: false,
                agree_needs: shown.needs,
                topic_id: id(1),
            }
        }
    }

    fn agree_html(position: &'static str, needs: Option<AgreeNeeds>, locale: UiLocale) -> String {
        render(
            AgreeHarness,
            AgreeHarnessProps {
                shown: AgreeShown {
                    position,
                    needs,
                    locale,
                },
            },
        )
    }

    /// The submit button's own tag.
    fn submit_tag(html: &str) -> &str {
        let start = html
            .find("id=\"record-statement-submit\"")
            .expect("the submit button");
        let start = html[..start].rfind('<').expect("its tag");
        &html[start..start + html[start..].find('>').expect("its end")]
    }

    #[test]
    fn agree_says_what_it_needs_before_submit() {
        use crate::member_states::tests::{check, understanding};
        use ideapot_wire::agreement::DecisionUnderstandingWire;
        use ideapot_wire::understanding::KeyQuestionWire;
        // What the viewer's Agree needs, at the agreement read's v3.
        let read = agreement(vec![member("owner", true), member("observer", false)]);
        let question = KeyQuestionWire {
            question_id: id(40),
            question: "Who signs?".into(),
            posed_by: "owner".into(),
            posed_at_micros: 0,
        };
        let mine = |checks: Vec<ideapot_wire::understanding::AlignmentCheckWire>, asked: bool| {
            let mut data = understanding();
            data.my_checks = checks;
            if asked {
                data.key_questions = vec![question.clone()];
            }
            data
        };
        let first = Some(AgreeNeeds::CheckFirst { version: 3 });
        for (data, expected) in [
            (mine(vec![check("Held", 3)], true), first),
            (mine(vec![check("Aligned", 2)], true), first),
            (mine(vec![], true), first),
            (mine(vec![check("Aligned", 3)], true), None),
            (mine(vec![check("Aligned", 3)], false), None),
            (
                mine(vec![check("Held", 3)], false),
                Some(AgreeNeeds::KeyQuestionFirst { version: 3 }),
            ),
        ] {
            assert_eq!(AgreeNeeds::of(&read, Some(&data)), expected, "{data:?}");
        }
        // Without the understanding read, the agreement read's own row says.
        let mut own = read.clone();
        own.related_members[0].understanding = DecisionUnderstandingWire::Own {
            outcome: "Aligned".into(),
            topic_version: 3,
        };
        assert_eq!(AgreeNeeds::of(&own, None), None);
        own.related_members[0].understanding = DecisionUnderstandingWire::Own {
            outcome: "Held".into(),
            topic_version: 3,
        };
        assert_eq!(AgreeNeeds::of(&own, None), first);

        // Drawn: the sentence under Statement describes it, with the one
        // step's link; nothing is blocked until Agree is chosen.
        let sentence =
            "Agree needs your aligned understanding check at Topic v3. Dissent and Hold do not.";
        let html = agree_html("", first, UiLocale::En);
        assert!(
            html.contains(&format!(
                "<p id=\"record-statement-position-hint\" class=\"input-control__hint\">{sentence}</p>"
            )),
            "{html}"
        );
        let select = &html[html.find("<select").expect("the select")..];
        let select = &select[..select.find('>').expect("its end")];
        assert!(
            select.contains("aria-describedby=\"record-statement-position-hint\""),
            "{select}"
        );
        assert!(
            html.contains(&format!(
                "id=\"record-statement-agree-step\" class=\"link-control\" href=\"/topics/{}/understanding\">Check your understanding at Topic v3</a>",
                id(1)
            )),
            "{html}"
        );
        assert!(
            html.find("record-statement-agree-step").unwrap()
                < html.find("id=\"record-statement-reason\"").unwrap(),
            "{html}"
        );
        assert!(!submit_tag(&html).contains("aria-disabled"), "{html}");
        // Agree chosen: the submit button stays focusable, blocked with the
        // same sentence beside it.
        let agree = agree_html("Agree", first, UiLocale::En);
        let submit = submit_tag(&agree);
        assert!(submit.contains("aria-disabled=\"true\""), "{submit}");
        assert!(!submit.contains(" disabled"), "{submit}");
        assert!(
            submit.contains("aria-describedby=\"record-statement-submit-reason\""),
            "{submit}"
        );
        assert!(
            agree.contains(&format!(
                "<p id=\"record-statement-submit-reason\" class=\"action-reason\">{sentence}</p>"
            )),
            "{agree}"
        );
        // Dissent and Hold are never blocked; the sentence stays.
        for position in ["Dissent", "Hold"] {
            let html = agree_html(position, first, UiLocale::En);
            assert!(
                !submit_tag(&html).contains("aria-disabled"),
                "{position}: {html}"
            );
            assert!(
                !html.contains("record-statement-submit-reason"),
                "{position}"
            );
            assert!(html.contains(sentence), "{position}: {html}");
        }
        // Aligned at the current version: nothing said, Agree not blocked.
        let aligned = agree_html("Agree", None, UiLocale::En);
        assert!(!submit_tag(&aligned).contains("aria-disabled"), "{aligned}");
        for gone in [
            "record-statement-position-hint",
            "record-statement-agree-step",
            "Agree needs",
        ] {
            assert!(!aligned.contains(gone), "{gone}: {aligned}");
        }
        // Nothing to check against: it says so and leads to a key question.
        let none = agree_html(
            "Agree",
            Some(AgreeNeeds::KeyQuestionFirst { version: 3 }),
            UiLocale::En,
        );
        assert!(
            none.contains("Agree needs an aligned understanding check at Topic v3, and this topic has no key question to check against yet."),
            "{none}"
        );
        assert!(none.contains(">Add a key question</a>"), "{none}");
        assert!(
            submit_tag(&none).contains("aria-disabled=\"true\""),
            "{none}"
        );
        // Korean: the sentence, the reason and the link, with no English.
        let ko = agree_html("Agree", first, UiLocale::Ko);
        let korean =
            "동의하려면 맥락 v3에서 내 이해 확인이 정렬되어야 합니다. 이견과 보류에는 필요하지 않습니다.";
        assert_eq!(ko.matches(korean).count(), 2, "{ko}");
        assert!(ko.contains(">맥락 v3에서 내 이해 확인하기</a>"), "{ko}");
        for english in [sentence, "Check your understanding at Topic v3"] {
            assert!(!ko.contains(english), "{english}: {ko}");
        }
    }

    // ── The server's refusal when the form foresaw nothing (12.25 F4) ─────

    #[derive(Clone, PartialEq)]
    struct RefusedShown {
        draft: StatementDraft,
        issues: Vec<Issue<StatementField>>,
        status: Option<FormStatus>,
    }

    #[component]
    fn RefusedHarness(shown: RefusedShown) -> Element {
        use_context_provider(|| UiLocale::En);
        rsx! {
            StatementFormView {
                base: "record-statement",
                draft: shown.draft.clone(),
                issues: Issues::new(shown.issues.clone()),
                status: shown.status.clone(),
                busy: false,
                agree_needs: None,
                topic_id: TOPIC,
            }
        }
    }

    /// When the reads said the viewer's understanding is aligned (no
    /// `agree_needs`, nothing blocked) and the server still refuses the
    /// `Agree` (the domain's `AlignRequired` sentence), that refusal is the
    /// safety net: the status line says it as the form says every refusal,
    /// and the position, the reason and the audience stay as they were.
    #[test]
    fn an_agree_the_server_refuses_is_said_and_keeps_the_draft() {
        let refusal = MessageCodeWire::AlignRequired { topic_version: 3 };
        let reason = "The pilot is ready";
        let mut model = FormModel::<StatementSpec>::default();
        model.pin(&StatementCtx {
            topic_version: 3,
            wording_version: 1,
        });
        model.edit(StatementEdit::Position(
            crate::machine_text::STATEMENT_AGREE.into(),
        ));
        model.edit(StatementEdit::Reason(reason.into()));
        model.edit(StatementEdit::Audience(
            crate::machine_text::REASON_RELATED_MEMBERS.into(),
        ));
        let _ = sent(&mut model);
        let generation = model.generation;
        let _ = model.settle(generation, Err(crate::test_support::coded(refusal)));
        assert_eq!(
            model.status,
            Some(FormStatus::Rejected(crate::test_support::refusal(refusal)))
        );
        assert!(model.issues.is_empty(), "the refusal names no field");
        assert_eq!(model.draft.position, crate::machine_text::STATEMENT_AGREE);
        assert_eq!(model.draft.reason, reason);
        assert_eq!(
            model.draft.audience,
            crate::machine_text::REASON_RELATED_MEMBERS
        );
        let html = render(
            RefusedHarness,
            RefusedHarnessProps {
                shown: RefusedShown {
                    draft: model.draft.clone(),
                    issues: model.issues.clone().into_vec(),
                    status: model.status.clone(),
                },
            },
        );
        // The status line: an alert with the refusal after "Not committed".
        assert_eq!(
            html.matches("id=\"record-statement-status\"").count(),
            1,
            "{html}"
        );
        let status = &html[html.find("id=\"record-statement-status\"").unwrap()..];
        let status = &status[..status.find("</p>").expect("the status line's end")];
        assert!(status.contains("role=\"alert\""), "{status}");
        assert!(
            status.contains(
                ">Not committed: Agreeing requires your aligned understanding check at Topic v3. Your inputs are retained.</span>"
            ),
            "{status}"
        );
        // The inputs are kept: the chosen position, the reason and the
        // audience.
        let agree = &html[html.find("<option value=\"Agree\"").expect("Agree")..];
        assert!(
            agree[..agree.find("</option>").unwrap()].contains("selected"),
            "{html}"
        );
        let audience = &html[html
            .find("<option value=\"RelatedMembers\"")
            .expect("Related members")..];
        assert!(
            audience[..audience.find("</option>").unwrap()].contains("selected"),
            "{html}"
        );
        let field = &html[html
            .find("id=\"record-statement-reason\"")
            .expect("the reason")..];
        assert!(
            field[..field.find('>').unwrap()].contains(&format!("value=\"{reason}\"")),
            "{html}"
        );
        // Nothing was foreseen: no step link and the submit button is not
        // blocked, so the server's sentence is the one said.
        assert!(!html.contains("record-statement-agree-step"), "{html}");
        assert!(!submit_tag(&html).contains("aria-disabled"), "{html}");
    }
}
