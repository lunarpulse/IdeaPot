// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Ports for model inference and owner-scoped AI-session reads.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{
    AiSessionEvent, AiSessionState, ApprovalKeyState, ContentRef, DataProcessingApprovalSet,
    EventId, LedgerPosition, PortError, RecordedDomainEvent, Uuid,
};
use ideapot_domain::ai_session::{ExpertRequestScope, ExpertRequestStatus};
use ideapot_domain::expert_exchange::{
    evolve as evolve_expert_exchange, ExpertExchangeEvent, ExpertExchangeState,
    ExpertExchangeStatus,
};

/// The language the requester wants the model to write in. The caller picks
/// it when a command starts; it only selects one product sentence in the
/// instructions and never reaches the data, digests or stored content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnswerLanguage {
    #[default]
    English,
    Korean,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRequest {
    pub model_id: String,
    /// Product-owned sentences and product-computed numbers only; never
    /// member or earlier model text.
    pub instructions: String,
    /// Member and earlier model text with the frames that describe it.
    pub data: String,
    pub purpose: String,
    pub topic_id: Uuid,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelAnswer {
    pub evidence: Vec<String>,
    pub hypotheses: Vec<String>,
    pub unknowns: Vec<String>,
    #[serde(default)]
    pub inaccessible_evidence_count: u32,
    #[serde(default)]
    pub partial_perspective: PartialPerspective,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale: Vec<ideapot_wire::AiStaleReasonWire>,
    #[serde(default)]
    pub follow_up: Option<FollowUpQuestion>,
    /// Only a breadth and depth check fills this; the question, summary and
    /// wording clarification paths clear it. Empty values are not serialized,
    /// so existing answers keep their bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub coverage: Vec<CoverageFinding>,
    /// Only a breadth and depth check fills this: key questions proposed for
    /// the requester only. Cleared on the question, summary and wording
    /// clarification paths; empty values are not serialized, so existing
    /// answers keep their bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub key_questions: Vec<ProposedKeyQuestion>,
    /// Only a wording clarification fills this: the suggestion for the
    /// requester only. Cleared on the question, summary and check paths;
    /// `None` is not serialized, so existing answers keep their bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clarification: Option<WordingClarificationProposal>,
    /// Only a claim draft proposal fills this: the private claim text and
    /// its source excerpts, for the requester only. Cleared on every other
    /// path; `None` is not serialized, so existing answers keep their bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim_draft: Option<ClaimDraftModelProposal>,
    /// Only an automatic-question call fills this: the one next question the
    /// AI proposes to the owner. The model selects no owner, recipient, scope
    /// or state. Cleared on every other path; `None` is not serialized, so
    /// existing answers keep their bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automatic_question: Option<AutomaticModelQuestion>,
    /// Only an automatic answer-review call fills this: what the owner's
    /// answer settled and what it leaves open. Cleared on every other path;
    /// `None` is not serialized, so existing answers keep their bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automatic_review: Option<AutomaticAnswerReview>,
    /// Only an automatic context-check call fills this: findings about the
    /// open scope. Cleared on every other path; `None` is not serialized, so
    /// existing answers keep their bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automatic_context_check: Option<AutomaticContextCheck>,
    /// Only an expert recipient suggestion call fills this: an order and a
    /// short reason over the candidates the prompt named, for the requester
    /// only. Never stored. Cleared on every other path; `None` is not
    /// serialized, so existing answers keep their bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expert_suggestion: Option<ExpertSuggestionProposal>,
}

/// The model's proposed order of expert request recipients. `member_id` is
/// read back as written by the model: an id outside the candidate set the
/// prompt named is discarded by the caller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpertSuggestionProposal {
    pub ranked: Vec<ExpertSuggestionItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpertSuggestionItem {
    pub member_id: String,
    pub reason: String,
}

impl ModelAnswer {
    /// What a reader gets of an output made from an original whose deletion
    /// was requested: no text of any kind, and the one reason. The reason is
    /// the deletion request for a reader who may ask about it; presenting the
    /// answer (`AiImpact::present`, `shown_stale`) replaces it with
    /// `SourceWithdrawn` for every other reader. Never stored: it replaces a
    /// stored answer when it is read.
    pub fn withheld() -> Self {
        Self {
            evidence: Vec::new(),
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective::default(),
            stale: vec![ideapot_wire::AiStaleReasonWire::SourceDeletionRequested],
            follow_up: None,
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
        }
    }
}

/// Prefix of each source frame header the assembler writes in a claim draft
/// prompt: `Claim source <source> (<utf8_byte_count> bytes):\n`, then exactly
/// that many UTF-8 bytes of the source body and `\n`.
pub const CLAIM_DRAFT_SOURCE_FRAME_PREFIX: &str = "Claim source ";

/// Which text of a turn a session read is filling in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnSlot {
    Question,
    Answer,
}

/// What a session read gives for the question or answer of a turn whose body
/// was erased on a deletion request: nothing for a question, and for an answer
/// what every reader already gets of an output made from a requested original
/// ([`ModelAnswer::withheld`]), so each consumer of a stored answer keeps
/// parsing and the withholding judgment decides what is shown. Every backend
/// calls this for a reference that has an erasure record and nowhere else: a
/// body that is simply missing stays an error.
pub fn erased_turn_text(slot: TurnSlot) -> String {
    match slot {
        TurnSlot::Question => String::new(),
        // A struct of strings and lists always encodes; the empty string is
        // unreachable and would fail loudly in the consumer's parse.
        TurnSlot::Answer => serde_json::to_string(&ModelAnswer::withheld()).unwrap_or_default(),
    }
}

/// The model's proposed claim text with verbatim source excerpts. It names
/// no domain identifier: `source` is the assembler's 1-based ordinal, and
/// `excerpt` is a nonempty exact substring of that source's body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimDraftModelProposal {
    pub body: String,
    pub citations: Vec<ClaimDraftModelCitation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimDraftModelCitation {
    pub source: u32,
    pub excerpt: String,
}

/// Byte-0 prefix of an automatic-question prompt's assembler-owned topic
/// frame: `Automatic question topic (<utf8_byte_count> bytes):\n`, then
/// exactly that many bytes of topic text, then the rest of the prompt.
pub const AUTOMATIC_QUESTION_TOPIC_PREFIX: &str = "Automatic question topic (";

/// The question and reason an automatic-question call proposes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomaticModelQuestion {
    pub question: String,
    pub reason: String,
    /// Handles of the offered existing evidence the model judged sufficient to
    /// make this question unnecessary; empty when it judged none. Only the
    /// handles the prompt offered count, and the server verifies each again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sufficient_evidence: Vec<String>,
}

/// Byte-0 prefix of an automatic answer-review prompt's assembler-owned
/// answer frame: `Automatic answer review (<utf8_byte_count> bytes):\n`, then
/// exactly that many bytes of the owner's answer text, then `\n`.
pub const AUTOMATIC_ANSWER_REVIEW_PREFIX: &str = "Automatic answer review (";

/// Byte-0 prefix of an automatic context-check prompt's assembler-owned
/// frame: `Automatic context check (<utf8_byte_count> bytes):\n`, then exactly
/// that many bytes of the open items joined by `\n`, then `\n`.
pub const AUTOMATIC_CONTEXT_CHECK_PREFIX: &str = "Automatic context check (";

/// What an automatic answer-review call found settled and still open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomaticAnswerReview {
    pub settled: Vec<String>,
    pub open: Vec<String>,
}

/// What an automatic context-check call found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomaticContextCheck {
    pub findings: Vec<String>,
}

/// The AI's clearer decision wording, conditions and uncertainty, and every
/// point where the clearer text may change meaning, scope or conditions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordingClarificationProposal {
    pub wording: String,
    /// Empty means no conditions.
    #[serde(default)]
    pub conditions: String,
    /// Empty means no uncertainty.
    #[serde(default)]
    pub uncertainty: String,
    #[serde(default)]
    pub change_points: Vec<MeaningChangePoint>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeaningChangePoint {
    pub field: ClarifiedField,
    pub point: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClarifiedField {
    Wording,
    Conditions,
    Uncertainty,
}

/// Stored body of a wording clarification request (the `QuestionAnswered`
/// question ref): the versions the requester saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordingClarificationRequest {
    pub topic_version: u64,
    pub wording_version: u64,
}

/// Stored body of a wording clarification result (the `QuestionAnswered`
/// answer ref). `answer.clarification` is always `Some` and normalized.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordingClarificationOutput {
    pub answer: ModelAnswer,
    pub topic_version: u64,
    pub wording_version: u64,
    /// The suggestion equals the stored wording, conditions and uncertainty.
    pub unchanged: bool,
    pub premises_used: u32,
    pub premises_omitted: u32,
}

/// One key question the AI proposed to the requester, with the common
/// misunderstandings the provided records contradict or qualify.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposedKeyQuestion {
    pub question: String,
    #[serde(default)]
    pub misunderstandings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageFinding {
    /// 1-based number of the requested area this finding answers; `None` is an
    /// area the AI designated.
    pub requested_area: Option<u32>,
    pub label: String,
    pub level: CoverageLevel,
    pub note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverageLevel {
    Covered,
    Shallow,
    Missing,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AreaImportance {
    #[default]
    Normal,
    High,
}

/// One area the requester named; the importance is the requester's choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckArea {
    pub label: String,
    #[serde(default)]
    pub importance: AreaImportance,
}

/// Stored body of the check request (the `QuestionAnswered` question ref).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreadthDepthCheckRequest {
    pub areas: Vec<CheckArea>,
}

/// How many records of each kind went into the check prompt.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordsUsed {
    pub perspective_records: u32,
    pub materials: u32,
    pub related_reasons: u32,
}

/// Stored body of the check result (the `QuestionAnswered` answer ref).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreadthDepthCheckOutput {
    pub answer: ModelAnswer,
    pub considered_members: Vec<Uuid>,
    pub unrepresented_members: Vec<Uuid>,
    pub records_used: RecordsUsed,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartialPerspective {
    pub input_budget: Option<u32>,
    pub missing: Vec<MissingPerspective>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerspectiveKind {
    UnresolvedDissent,
    Condition,
    Uncertainty,
    Objection,
    /// The record rests on a source the product never sends to the AI, so it
    /// was withheld without reading its body.
    SourceNotSent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingPerspective {
    pub kind: PerspectiveKind,
    pub target: PerspectiveTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PerspectiveTarget {
    Claim { id: Uuid },
    Invariant { id: Uuid },
    Disputes { from: Uuid, to: Uuid },
    Objection { id: Uuid },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUpQuestion {
    pub question: String,
    pub reason: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    Unavailable,
    InvalidResponse,
}
#[async_trait]
pub trait ModelPort: Send + Sync {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopicAiContext {
    pub topic_id: Uuid,
    pub reflected_position: LedgerPosition,
    pub title: ContentRef,
    pub purpose: ContentRef,
    pub title_text: String,
    pub purpose_text: String,
}
/// Exact recorded inputs for one generated output, joined from `EvidenceUsed`.
/// Missing provenance denotes a legacy output with unknown dependencies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionProvenance {
    pub output_id: ContentRef,
    pub command_id: Uuid,
    pub used_content: Vec<ContentRef>,
    pub used_event_ids: Vec<EventId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facilitation_mode: Option<String>,
    /// `EvidenceUsed.purpose` of the recorded output.
    #[serde(default)]
    pub purpose: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTurn {
    pub question: String,
    pub answer: String,
    pub question_ref: ContentRef,
    pub answer_ref: ContentRef,
    pub event_id: EventId,
    pub provenance: Option<SessionProvenance>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInsight {
    pub insight_id: Uuid,
    pub body: ContentRef,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSummary {
    pub summary_id: Uuid,
    pub turns: Vec<ContentRef>,
    pub materials: Vec<crate::MaterialCitation>,
    pub output: ContentRef,
    pub provenance: Option<SessionProvenance>,
}
/// One expert clarification request folded from the session stream. The text
/// is the stored body; the status is derived from the events seen so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertRequestRecord {
    pub request_id: Uuid,
    pub recipient_id: Uuid,
    pub question_ref: ContentRef,
    pub reason_ref: ContentRef,
    pub question: String,
    pub reason: String,
    pub scope: ExpertRequestScope,
    pub context_topic_version: u64,
    pub source_turn_id: EventId,
    pub status: ExpertRequestStatus,
    pub recorded_event_id: EventId,
    pub command_id: Uuid,
    pub dispatched_event_id: Option<EventId>,
    /// Envelope time (UTC microseconds) of the recording event.
    pub recorded_at_micros: i64,
    /// Envelope time of the dispatch event; `None` while unresolved.
    pub dispatched_at_micros: Option<i64>,
}

/// Shared by every backend so request lifecycle folding cannot drift. Bodies
/// are left empty; each backend fills them from the same read snapshot.
pub fn fold_expert_request(
    requests: &mut Vec<ExpertRequestRecord>,
    event: &AiSessionEvent,
    event_id: EventId,
    causation_id: Uuid,
    recorded_at_micros: i64,
) -> Result<(), PortError> {
    match event {
        AiSessionEvent::ExpertRequestRecorded {
            request_id,
            recipient_id,
            question,
            reason,
            scope,
            context_topic_version,
            source_turn_id,
            ..
        } => {
            if requests
                .iter()
                .any(|request| request.request_id == *request_id)
            {
                return Err(PortError::Unavailable(
                    "expert request recorded twice".into(),
                ));
            }
            requests.push(ExpertRequestRecord {
                request_id: *request_id,
                recipient_id: *recipient_id,
                question_ref: question.clone(),
                reason_ref: reason.clone(),
                question: String::new(),
                reason: String::new(),
                scope: *scope,
                context_topic_version: *context_topic_version,
                source_turn_id: *source_turn_id,
                status: ExpertRequestStatus::Unresolved,
                recorded_event_id: event_id,
                command_id: causation_id,
                dispatched_event_id: None,
                recorded_at_micros,
                dispatched_at_micros: None,
            });
        }
        AiSessionEvent::ExpertRequestDispatched { request_id, .. } => {
            let request = requests
                .iter_mut()
                .find(|request| request.request_id == *request_id)
                .ok_or_else(|| {
                    PortError::Unavailable("expert request dispatched without a record".into())
                })?;
            if request.status != ExpertRequestStatus::Unresolved {
                return Err(PortError::Unavailable(
                    "expert request dispatched twice".into(),
                ));
            }
            request.status = ExpertRequestStatus::Pending;
            request.dispatched_event_id = Some(event_id);
            request.dispatched_at_micros = Some(recorded_at_micros);
        }
        _ => {}
    }
    Ok(())
}
/// One adopted question of a private key-question set, bodies filled from the
/// same read snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptedKeyQuestionRecord {
    pub question_id: Uuid,
    pub proposal: u32,
    pub question_ref: ContentRef,
    pub question: String,
    pub edited: bool,
    pub misunderstandings: Vec<(ContentRef, String)>,
}

/// One private set the owner adopted, folded from the session stream in
/// ledger order. Bodies are left empty by the fold; each backend fills them
/// from the same read snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyQuestionSetRecord {
    pub set_id: Uuid,
    /// The check output the proposals came from.
    pub source: ContentRef,
    pub topic_version: u64,
    pub event_id: EventId,
    pub adopted_at_micros: i64,
    pub questions: Vec<AdoptedKeyQuestionRecord>,
}

/// Shared by every backend so set folding cannot drift.
pub fn fold_key_question_set(
    sets: &mut Vec<KeyQuestionSetRecord>,
    event: &AiSessionEvent,
    event_id: EventId,
    recorded_at_micros: i64,
) -> Result<(), PortError> {
    let AiSessionEvent::KeyQuestionsAdopted {
        set_id,
        source,
        topic_version,
        questions,
        ..
    } = event
    else {
        return Ok(());
    };
    if sets.iter().any(|set| set.set_id == *set_id) {
        return Err(PortError::Unavailable(
            "key question set adopted twice".into(),
        ));
    }
    sets.push(KeyQuestionSetRecord {
        set_id: *set_id,
        source: source.clone(),
        topic_version: *topic_version,
        event_id,
        adopted_at_micros: recorded_at_micros,
        questions: questions
            .iter()
            .map(|question| AdoptedKeyQuestionRecord {
                question_id: question.question_id,
                proposal: question.proposal,
                question_ref: question.question.clone(),
                question: String::new(),
                edited: question.edited,
                misunderstandings: question
                    .misunderstandings
                    .iter()
                    .map(|reference| (reference.clone(), String::new()))
                    .collect(),
            })
            .collect(),
    });
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiSessionView {
    pub state: AiSessionState,
    pub version: u64,
    pub authorization_position: LedgerPosition,
    pub turns: Vec<SessionTurn>,
    /// Breadth and depth checks, split out of `turns` by
    /// `split_breadth_depth_checks`: question = request JSON, answer = output JSON.
    pub breadth_depth_checks: Vec<SessionTurn>,
    /// Wording clarifications, split out of `turns` by
    /// `split_wording_clarifications`: question = request JSON, answer = output JSON.
    pub wording_clarifications: Vec<SessionTurn>,
    /// Private claim draft proposals, split out of `turns` by
    /// `split_claim_drafts`: question = request JSON, answer = output JSON.
    pub claim_drafts: Vec<SessionTurn>,
    /// Raw automatic-question outputs, split out of `turns` by
    /// `split_automatic_question_outputs`. Owner-only; never shared metadata.
    pub automatic_question_outputs: Vec<SessionTurn>,
    /// Raw automatic answer-review and context-check outputs, split out of
    /// `turns` by `split_automatic_step_outputs`. Owner-only.
    pub automatic_step_outputs: Vec<SessionTurn>,
    /// Owner-wide automatic-run projection, folded from the session stream.
    pub automatic_runs: Vec<crate::AutomaticRunView>,
    pub insights: Vec<SessionInsight>,
    pub summaries: Vec<SessionSummary>,
    /// Private key-question sets the owner adopted, in ledger order.
    pub key_question_sets: Vec<KeyQuestionSetRecord>,
    pub expert_requests: Vec<ExpertRequestRecord>,
}

/// Moves every breadth and depth check out of `turns`, keeping order. Every
/// backend calls this right after attaching provenance, so no turn consumer
/// (Q&A list, sharing, reuse, summary, expert request, prompt history) sees a
/// check. A turn without provenance is a legacy question and stays.
pub fn split_breadth_depth_checks(turns: &mut Vec<SessionTurn>) -> Vec<SessionTurn> {
    split_purpose(
        turns,
        ideapot_domain::ai_session::BREADTH_DEPTH_CHECK_PURPOSE,
    )
}

/// Moves every wording clarification out of `turns`, keeping order. Every
/// backend calls this right beside `split_breadth_depth_checks`, so no turn
/// consumer sees a suggestion. A turn without provenance stays.
pub fn split_wording_clarifications(turns: &mut Vec<SessionTurn>) -> Vec<SessionTurn> {
    split_purpose(
        turns,
        ideapot_domain::ai_session::WORDING_CLARIFICATION_PURPOSE,
    )
}

/// Moves every claim draft proposal out of `turns`, keeping order. Every
/// backend calls this right beside `split_wording_clarifications`, so no turn
/// consumer sees a private draft. A turn without provenance stays.
pub fn split_claim_drafts(turns: &mut Vec<SessionTurn>) -> Vec<SessionTurn> {
    split_purpose(
        turns,
        ideapot_domain::ai_session::CLAIM_DRAFT_PROPOSAL_PURPOSE,
    )
}

/// Moves every raw automatic-question output out of `turns`, keeping order,
/// so no turn consumer (Q&A list, reuse, sharing, prompt history) sees one.
/// Every backend calls this beside the other splits. A turn without
/// provenance stays.
pub fn split_automatic_question_outputs(turns: &mut Vec<SessionTurn>) -> Vec<SessionTurn> {
    split_purpose(
        turns,
        ideapot_domain::ai_session::AUTOMATIC_QUESTION_PURPOSE,
    )
}

/// Moves every raw automatic answer-review and context-check output out of
/// `turns`, keeping their ledger order, so no turn consumer sees one. Every
/// backend calls this right after `split_automatic_question_outputs`. A turn
/// without provenance stays.
pub fn split_automatic_step_outputs(turns: &mut Vec<SessionTurn>) -> Vec<SessionTurn> {
    let is_step = |purpose: &str| {
        purpose == ideapot_domain::ai_session::AUTOMATIC_ANSWER_REVIEW_PURPOSE
            || purpose == ideapot_domain::ai_session::AUTOMATIC_CONTEXT_CHECK_PURPOSE
    };
    split_where(turns, |turn| {
        turn.provenance
            .as_ref()
            .is_some_and(|provenance| is_step(&provenance.purpose))
    })
}

fn split_purpose(turns: &mut Vec<SessionTurn>, purpose: &str) -> Vec<SessionTurn> {
    split_where(turns, |turn| {
        turn.provenance
            .as_ref()
            .is_some_and(|provenance| provenance.purpose == purpose)
    })
}

fn split_where(
    turns: &mut Vec<SessionTurn>,
    matches: impl Fn(&SessionTurn) -> bool,
) -> Vec<SessionTurn> {
    let mut split = Vec::new();
    let mut kept = Vec::with_capacity(turns.len());
    for turn in std::mem::take(turns) {
        if matches(&turn) {
            split.push(turn);
        } else {
            kept.push(turn);
        }
    }
    *turns = kept;
    split
}

/// One request's exchange folded from its exchange stream. Bodies are empty
/// until the backend fills the answer (when `Answered`) or the note (when
/// `Declined`) from the same read snapshot; a withdrawn answer never gets one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertExchangeRecord {
    pub request_id: Uuid,
    /// Number of exchange events folded; the stream's current version.
    pub version: u64,
    pub status: ExpertExchangeStatus,
    pub responder_id: Option<Uuid>,
    pub answer_ref: Option<ContentRef>,
    pub answer: Option<String>,
    pub note_ref: Option<ContentRef>,
    pub note: Option<String>,
    pub context_topic_version: Option<u64>,
    pub responded_event_id: Option<EventId>,
    pub responded_at_micros: Option<i64>,
    /// Envelope time of a withdrawal event, if any.
    pub closed_at_micros: Option<i64>,
}

impl ExpertExchangeRecord {
    /// A request with no exchange event yet.
    pub fn open(request_id: Uuid) -> Self {
        Self {
            request_id,
            version: 0,
            status: ExpertExchangeStatus::Open,
            responder_id: None,
            answer_ref: None,
            answer: None,
            note_ref: None,
            note: None,
            context_topic_version: None,
            responded_event_id: None,
            responded_at_micros: None,
            closed_at_micros: None,
        }
    }
}

/// Shared by every backend so exchange folding cannot drift. Events must be
/// applied in stream order; anything the lifecycle does not allow is a stored
/// ordering violation.
pub fn fold_expert_exchange(
    record: &mut ExpertExchangeRecord,
    event: &ExpertExchangeEvent,
    event_id: EventId,
    recorded_at_micros: i64,
) -> Result<(), PortError> {
    if event.request_id() != record.request_id {
        return Err(PortError::Unavailable(
            "expert exchange event for another request".into(),
        ));
    }
    let mut state = ExpertExchangeState {
        status: record.status,
        responder_id: record.responder_id,
    };
    evolve_expert_exchange(&mut state, event)
        .map_err(|_| PortError::Unavailable("expert exchange events out of order".into()))?;
    record.status = state.status;
    record.responder_id = state.responder_id;
    record.version += 1;
    match event {
        ExpertExchangeEvent::ExpertAnswerRecorded {
            answer,
            context_topic_version,
            ..
        } => {
            record.answer_ref = Some(answer.clone());
            record.context_topic_version = Some(*context_topic_version);
            record.responded_event_id = Some(event_id);
            record.responded_at_micros = Some(recorded_at_micros);
        }
        ExpertExchangeEvent::ExpertRequestDeclined {
            note,
            context_topic_version,
            ..
        } => {
            record.note_ref = note.clone();
            record.context_topic_version = Some(*context_topic_version);
            record.responded_event_id = Some(event_id);
            record.responded_at_micros = Some(recorded_at_micros);
        }
        ExpertExchangeEvent::ExpertAnswerWithdrawn { .. }
        | ExpertExchangeEvent::ExpertRequestWithdrawn { .. } => {
            record.closed_at_micros = Some(recorded_at_micros);
        }
    }
    Ok(())
}

impl ExpertExchangeRecord {
    /// Body references the backend must read: the answer only while `Answered`,
    /// the note only while `Declined`. A withdrawn answer is never read again.
    pub fn body_refs(&self) -> (Option<&ContentRef>, Option<&ContentRef>) {
        (
            if self.status == ExpertExchangeStatus::Answered {
                self.answer_ref.as_ref()
            } else {
                None
            },
            if self.status == ExpertExchangeStatus::Declined {
                self.note_ref.as_ref()
            } else {
                None
            },
        )
    }
}

/// A dispatched request one participant is a party to, with its exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertExchangeEntry {
    pub session_id: Uuid,
    /// The owner of the session the request was recorded on.
    pub requester_id: Uuid,
    pub topic_id: Uuid,
    pub request: ExpertRequestRecord,
    pub exchange: ExpertExchangeRecord,
}

/// Dispatched requests a participant is a party to, read from one snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticipantExpertExchanges {
    /// Ordered by `(dispatched_at_micros desc, request_id desc)`.
    pub entries: Vec<ExpertExchangeEntry>,
    /// The ledger head of the same read snapshot.
    pub position: LedgerPosition,
}

/// Every approval key of one topic, read from one snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataProcessingKeys {
    /// Ordered by `(provider, purpose)`. A withdrawn key stays listed.
    pub keys: Vec<ApprovalKeyState>,
    /// The ledger head of the same read snapshot.
    pub position: LedgerPosition,
}

/// Reads behind the approval panel and the change preview. They carry no
/// authorization: the caller decides who may read a topic's approvals.
#[async_trait]
pub trait DataProcessingReadPort: Send + Sync {
    async fn data_processing_keys(&self, topic_id: Uuid) -> Result<DataProcessingKeys, PortError>;

    /// Approval and withdrawal events of one key in ledger order, with their
    /// recorded headers (actor and time). Earlier list-shaped events and the
    /// cutover seed are not part of it.
    async fn data_processing_history(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Vec<RecordedDomainEvent>, PortError>;
}

#[async_trait]
pub trait AiSessionReadPort: crate::ports::access::AccessReadPort + Send + Sync {
    async fn session_content(&self, session_id: Uuid) -> Result<Option<AiSessionView>, PortError>;
    async fn session_facts_for_topic(&self, topic_id: Uuid)
        -> Result<Vec<(Uuid, Uuid)>, PortError>;
    /// Session metadata only; application policy must authorize before reading content.
    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError>;
    async fn topic_content(&self, topic_id: Uuid) -> Result<Option<TopicAiContext>, PortError>;
    /// The approval in force for one `(topic, provider, purpose)` key and the
    /// authorization-ledger head observed in the same read snapshot. `None`
    /// when the key was never approved or its approval was withdrawn: nothing
    /// may be sent for it.
    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Option<(DataProcessingApprovalSet, LedgerPosition)>, PortError>;
    /// Recorded recipient of one request on a session stream. Metadata only:
    /// request bodies are not read, so notification paths can call it.
    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError>;
    /// Dispatched (`Pending`) requests on any session of the topic whose
    /// session owner or recorded recipient is `participant`, each with its
    /// folded exchange. Bodies read are only those requests' question and
    /// reason and, by exchange status, the answer (`Answered`) or note
    /// (`Declined`), never other session content. No authorization is decided
    /// here; the caller MUST apply `expert_request_visible` and, before any
    /// response body leaves the service, `expert_response_visible`.
    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        participant: Uuid,
    ) -> Result<ParticipantExpertExchanges, PortError>;
}
