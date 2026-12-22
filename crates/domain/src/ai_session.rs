// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Private AI-session aggregate and its ledger vocabulary.

use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::hashchain::EventId;
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

use crate::access::TopicAccessFacts;
use crate::claim::MaterialCitation;
use crate::topic::ContentRef;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordInsight {
    pub session_id: Uuid,
    pub owner_id: Uuid,
    pub insight_id: Uuid,
    pub body: ContentRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposeSummary {
    pub session_id: Uuid,
    pub owner_id: Uuid,
    pub summary_id: Uuid,
    pub turns: Vec<ContentRef>,
    pub materials: Vec<MaterialCitation>,
    pub generation: AskQuestion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenAiSession {
    pub session_id: Uuid,
    pub topic_id: Uuid,
    pub owner_id: Uuid,
    pub title: ContentRef,
    pub purpose: ContentRef,
    pub question_limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskQuestion {
    pub session_id: Uuid,
    pub owner_id: Uuid,
    pub question: ContentRef,
    pub answer: ContentRef,
    pub used_content: Vec<ContentRef>,
    pub used_event_ids: Vec<EventId>,
    pub model_id: String,
    pub assembly_version: String,
    pub authorization_position: i64,
    pub excluded_count: u32,
    pub excluded_reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facilitation_mode: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaiseQuestionLimit {
    pub session_id: Uuid,
    pub new_limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeAiSession {
    pub session_id: Uuid,
    pub owner_id: Uuid,
}

/// Who may read a request body. 4.4 has one closed value; wider audiences are
/// a later, separate decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpertRequestScope {
    Recipient,
}

impl CanonicalEncode for ExpertRequestScope {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Recipient => "Recipient",
        });
    }
}

/// One question the owner adopted into a private set: the human-confirmed
/// sentence and the AI's possible-misunderstanding sentences copied as written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdoptedKeyQuestion {
    pub question_id: Uuid,
    /// 1-based position of the proposal in the check output.
    pub proposal: u32,
    pub question: ContentRef,
    pub edited: bool,
    pub misunderstandings: Vec<ContentRef>,
}

impl CanonicalEncode for AdoptedKeyQuestion {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("edited", &self.edited);
        enc.field("misunderstandings", &self.misunderstandings);
        enc.field("proposal", &self.proposal);
        enc.field("question", &self.question);
        enc.field("question_id", &self.question_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptKeyQuestions {
    pub session_id: Uuid,
    pub owner_id: Uuid,
    pub set_id: Uuid,
    pub source: ContentRef,
    pub topic_version: u64,
    pub questions: Vec<AdoptedKeyQuestion>,
}

/// Most questions one private set may hold.
pub const MAX_ADOPTED_KEY_QUESTIONS: usize = 5;
/// Most possible misunderstandings one adopted question may carry.
pub const MAX_KEY_QUESTION_MISUNDERSTANDINGS: usize = 3;

/// Request lifecycle created by this story: recorded only, or sent once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpertRequestStatus {
    Unresolved,
    Pending,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestExpert {
    pub session_id: Uuid,
    pub owner_id: Uuid,
    pub request_id: Uuid,
    pub recipient_id: Uuid,
    pub question: ContentRef,
    pub reason: ContentRef,
    pub scope: ExpertRequestScope,
    pub source_turn_id: EventId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchExpertRequest {
    pub session_id: Uuid,
    pub owner_id: Uuid,
    pub request_id: Uuid,
}

/// The folded facts of one recorded request that the dispatch decision needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertRequestFacts {
    pub request_id: Uuid,
    pub recipient_id: Uuid,
    pub status: ExpertRequestStatus,
}

/// Why the session cannot spend a question right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetBlock {
    QuestionLimit,
    SessionPaused,
}
/// Which model-calling feature an admitted call belongs to. Closed: a new
/// feature is a new variant, never a free string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelCallKind {
    PrivateQuestion,
    ShareSummary,
    BreadthDepthCheck,
    WordingClarification,
    ClaimDraftProposal,
    AutomaticQuestions,
    AutomaticAnswerReview,
    AutomaticContextCheck,
    ExpertSuggestion,
}

impl CanonicalEncode for ModelCallKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::PrivateQuestion => "PrivateQuestion",
            Self::ShareSummary => "ShareSummary",
            Self::BreadthDepthCheck => "BreadthDepthCheck",
            Self::WordingClarification => "WordingClarification",
            Self::ClaimDraftProposal => "ClaimDraftProposal",
            Self::AutomaticQuestions => "AutomaticQuestions",
            Self::AutomaticAnswerReview => "AutomaticAnswerReview",
            Self::AutomaticContextCheck => "AutomaticContextCheck",
            Self::ExpertSuggestion => "ExpertSuggestion",
        });
    }
}

/// One model call admitted against the session budget. `used` is the budget
/// use after this admission; the debit is durable before the call starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdmittedModelCall {
    pub session_id: Uuid,
    pub call_id: Uuid,
    pub command_id: Uuid,
    pub kind: ModelCallKind,
    pub run_id: Option<Uuid>,
    pub used: u32,
}

impl AdmittedModelCall {
    /// The admission carried by `event`, if it is a `ModelCallAdmitted`.
    pub fn from_event(event: &AiSessionEvent) -> Option<Self> {
        match event {
            AiSessionEvent::ModelCallAdmitted(admitted) => Some(*admitted),
            _ => None,
        }
    }

    /// The first admission among `events`, as `decide_admit_model_call` emits it.
    pub fn from_events(events: &[AiSessionEvent]) -> Option<Self> {
        events.iter().find_map(Self::from_event)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiSessionEvent {
    InsightRecorded {
        session_id: Uuid,
        owner_id: Uuid,
        insight_id: Uuid,
        body: ContentRef,
    },
    SummaryComposed {
        session_id: Uuid,
        owner_id: Uuid,
        summary_id: Uuid,
        turns: Vec<ContentRef>,
        materials: Vec<MaterialCitation>,
        output: ContentRef,
    },
    SessionOpened {
        session_id: Uuid,
        topic_id: Uuid,
        owner_id: Uuid,
        title: ContentRef,
        purpose: ContentRef,
        question_limit: u32,
    },
    QuestionAnswered {
        session_id: Uuid,
        owner_id: Uuid,
        question: ContentRef,
        answer: ContentRef,
    },
    EvidenceUsed {
        output_id: ContentRef,
        purpose: String,
        recipient_id: Uuid,
        model_id: String,
        assembly_version: String,
        used_content: Vec<ContentRef>,
        used_event_ids: Vec<EventId>,
        authorization_position: i64,
        excluded_count: u32,
        excluded_reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        facilitation_mode: Option<String>,
    },
    QuestionBudgetDebited {
        session_id: Uuid,
        used: u32,
    },
    QuestionBudgetExhausted {
        session_id: Uuid,
    },
    QuestionLimitRaised {
        session_id: Uuid,
        new_limit: u32,
    },
    AiSessionResumed {
        session_id: Uuid,
        owner_id: Uuid,
    },
    ExpertRequestRecorded {
        session_id: Uuid,
        owner_id: Uuid,
        request_id: Uuid,
        topic_id: Uuid,
        recipient_id: Uuid,
        question: ContentRef,
        reason: ContentRef,
        scope: ExpertRequestScope,
        context_topic_version: u64,
        source_turn_id: EventId,
    },
    ExpertRequestDispatched {
        session_id: Uuid,
        request_id: Uuid,
    },
    KeyQuestionsAdopted {
        session_id: Uuid,
        owner_id: Uuid,
        set_id: Uuid,
        /// The breadth and depth check output the proposals came from.
        source: ContentRef,
        /// The topic version the set is bound to; a later version supersedes it.
        topic_version: u64,
        questions: Vec<AdoptedKeyQuestion>,
    },
    /// One model call admitted and debited against the session budget.
    ModelCallAdmitted(AdmittedModelCall),
    /// Links an admitted call to the output it produced.
    ModelCallOutputRecorded {
        session_id: Uuid,
        call_id: Uuid,
        output_id: ContentRef,
    },
    /// A private automatic-question run fact; the run's own fold owns its rules.
    AutomaticRun(crate::automatic_questions::AutomaticRunEvent),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSessionState {
    pub session_id: Uuid,
    pub topic_id: Uuid,
    pub owner_id: Uuid,
    pub title: ContentRef,
    pub purpose: ContentRef,
    pub question_limit: u32,
    pub questions_used: u32,
    pub exhausted: bool,
    pub resumed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiSessionError {
    InvalidLimit,
    OwnerMismatch,
    BudgetExhausted,
    InvalidIncrease,
    SessionMissing,
    RecipientIneligible,
    RequestAlreadyDispatched,
    InvalidKeyQuestions,
    /// The admission does not belong to this session or to the called feature.
    AdmissionMismatch,
}

pub fn initial_state() -> Option<AiSessionState> {
    None
}

pub fn decide_open(command: OpenAiSession) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if command.question_limit == 0 {
        return Err(AiSessionError::InvalidLimit);
    }
    Ok(vec![AiSessionEvent::SessionOpened {
        session_id: command.session_id,
        topic_id: command.topic_id,
        owner_id: command.owner_id,
        title: command.title,
        purpose: command.purpose,
        question_limit: command.question_limit,
    }])
}

/// Admit one new model call: reject for free when the budget cannot take it,
/// otherwise debit exactly one use (and exhaust on the last one) before the
/// call starts.
pub fn decide_admit_model_call(
    state: &AiSessionState,
    owner_id: Uuid,
    call_id: Uuid,
    command_id: Uuid,
    kind: ModelCallKind,
    run_id: Option<Uuid>,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if state.owner_id != owner_id {
        return Err(AiSessionError::OwnerMismatch);
    }
    if budget_block(state).is_some() {
        return Err(AiSessionError::BudgetExhausted);
    }
    let used = state.questions_used + 1;
    let mut events = vec![AiSessionEvent::ModelCallAdmitted(AdmittedModelCall {
        session_id: state.session_id,
        call_id,
        command_id,
        kind,
        run_id,
        used,
    })];
    if used == state.question_limit {
        events.push(AiSessionEvent::QuestionBudgetExhausted {
            session_id: state.session_id,
        });
    }
    Ok(events)
}

/// Check an admission belongs to this session and the called feature. The
/// budget is not consulted: the debit already happened at admission, so the
/// last admitted call may complete after it exhausted the session.
fn check_admission(
    state: &AiSessionState,
    admission: &AdmittedModelCall,
    kind: ModelCallKind,
) -> Result<(), AiSessionError> {
    if admission.session_id != state.session_id {
        return Err(AiSessionError::SessionMissing);
    }
    if admission.kind != kind {
        return Err(AiSessionError::AdmissionMismatch);
    }
    Ok(())
}

/// Output, evidence, then the link to the admitted call. No debit.
fn decide_admitted_output(
    state: &AiSessionState,
    command: AskQuestion,
    admission: &AdmittedModelCall,
    kind: ModelCallKind,
    purpose: &str,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if state.owner_id != command.owner_id {
        return Err(AiSessionError::OwnerMismatch);
    }
    if command.session_id != state.session_id {
        return Err(AiSessionError::SessionMissing);
    }
    check_admission(state, admission, kind)?;
    Ok(vec![
        AiSessionEvent::QuestionAnswered {
            session_id: state.session_id,
            owner_id: state.owner_id,
            question: command.question.clone(),
            answer: command.answer.clone(),
        },
        AiSessionEvent::EvidenceUsed {
            output_id: command.answer.clone(),
            purpose: purpose.to_owned(),
            recipient_id: state.owner_id,
            model_id: command.model_id,
            assembly_version: command.assembly_version,
            used_content: command.used_content,
            used_event_ids: command.used_event_ids,
            authorization_position: command.authorization_position,
            excluded_count: command.excluded_count,
            excluded_reason: command.excluded_reason,
            facilitation_mode: command.facilitation_mode,
        },
        AiSessionEvent::ModelCallOutputRecorded {
            session_id: state.session_id,
            call_id: admission.call_id,
            output_id: command.answer,
        },
    ])
}

pub fn decide_ask(
    state: &AiSessionState,
    command: AskQuestion,
    admission: &AdmittedModelCall,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    decide_admitted_output(
        state,
        command,
        admission,
        ModelCallKind::PrivateQuestion,
        "private-question",
    )
}

/// `Some` when the session cannot spend another question: the limit is used up,
/// or it was exhausted and the owner has not resumed it since.
pub fn budget_block(state: &AiSessionState) -> Option<BudgetBlock> {
    if state.questions_used >= state.question_limit {
        Some(BudgetBlock::QuestionLimit)
    } else if state.exhausted && !state.resumed {
        Some(BudgetBlock::SessionPaused)
    } else {
        None
    }
}

/// One question's debit; the last one also exhausts the session. Callers must
/// have checked `budget_block` first.
fn debit_events(state: &AiSessionState) -> Vec<AiSessionEvent> {
    let used = state.questions_used + 1;
    let mut events = vec![AiSessionEvent::QuestionBudgetDebited {
        session_id: state.session_id,
        used,
    }];
    if used == state.question_limit {
        events.push(AiSessionEvent::QuestionBudgetExhausted {
            session_id: state.session_id,
        });
    }
    events
}

/// A recipient must be a current related topic member other than the requester.
/// Relatedness is a subset of membership, but both are checked so a stale
/// related entry never grants a request on its own.
pub fn expert_recipient_eligible(
    facts: &TopicAccessFacts,
    requester: Uuid,
    recipient: Uuid,
) -> bool {
    recipient != requester
        && facts.members.contains(&recipient)
        && facts.related.contains(&recipient)
}

/// Record a human-confirmed request and, when the session can spend a question,
/// send it in the same decision. A blocked session records it unresolved.
pub fn decide_request_expert(
    state: &AiSessionState,
    facts: &TopicAccessFacts,
    command: RequestExpert,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if command.session_id != state.session_id {
        return Err(AiSessionError::SessionMissing);
    }
    if command.owner_id != state.owner_id {
        return Err(AiSessionError::OwnerMismatch);
    }
    if !expert_recipient_eligible(facts, command.owner_id, command.recipient_id) {
        return Err(AiSessionError::RecipientIneligible);
    }
    let mut events = vec![AiSessionEvent::ExpertRequestRecorded {
        session_id: state.session_id,
        owner_id: state.owner_id,
        request_id: command.request_id,
        topic_id: state.topic_id,
        recipient_id: command.recipient_id,
        question: command.question,
        reason: command.reason,
        scope: command.scope,
        context_topic_version: facts.version,
        source_turn_id: command.source_turn_id,
    }];
    if budget_block(state).is_none() {
        events.push(AiSessionEvent::ExpertRequestDispatched {
            session_id: state.session_id,
            request_id: command.request_id,
        });
        events.extend(debit_events(state));
    }
    Ok(events)
}

/// Send an already recorded unresolved request; only the owner's explicit
/// command moves it, never a resume or a limit raise.
pub fn decide_dispatch_expert_request(
    state: &AiSessionState,
    facts: &TopicAccessFacts,
    request: &ExpertRequestFacts,
    command: DispatchExpertRequest,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if command.session_id != state.session_id || command.request_id != request.request_id {
        return Err(AiSessionError::SessionMissing);
    }
    if command.owner_id != state.owner_id {
        return Err(AiSessionError::OwnerMismatch);
    }
    if request.status != ExpertRequestStatus::Unresolved {
        return Err(AiSessionError::RequestAlreadyDispatched);
    }
    if !expert_recipient_eligible(facts, command.owner_id, request.recipient_id) {
        return Err(AiSessionError::RecipientIneligible);
    }
    if budget_block(state).is_some() {
        return Err(AiSessionError::BudgetExhausted);
    }
    let mut events = vec![AiSessionEvent::ExpertRequestDispatched {
        session_id: state.session_id,
        request_id: command.request_id,
    }];
    events.extend(debit_events(state));
    Ok(events)
}

pub fn decide_record_insight(
    state: &AiSessionState,
    command: RecordInsight,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if command.session_id != state.session_id {
        return Err(AiSessionError::SessionMissing);
    }
    if command.owner_id != state.owner_id {
        return Err(AiSessionError::OwnerMismatch);
    }
    Ok(vec![AiSessionEvent::InsightRecorded {
        session_id: state.session_id,
        owner_id: state.owner_id,
        insight_id: command.insight_id,
        body: command.body,
    }])
}

pub fn decide_compose_summary(
    state: &AiSessionState,
    command: ComposeSummary,
    admission: &AdmittedModelCall,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if command.session_id != state.session_id {
        return Err(AiSessionError::SessionMissing);
    }
    if command.owner_id != state.owner_id {
        return Err(AiSessionError::OwnerMismatch);
    }
    let output = command.generation.answer.clone();
    let mut generation = command.generation;
    generation.facilitation_mode = None;
    let mut events = decide_admitted_output(
        state,
        generation,
        admission,
        ModelCallKind::ShareSummary,
        "share-summary",
    )?;
    events[0] = AiSessionEvent::SummaryComposed {
        session_id: state.session_id,
        owner_id: state.owner_id,
        summary_id: command.summary_id,
        turns: command.turns,
        materials: command.materials,
        output,
    };
    Ok(events)
}

/// `EvidenceUsed.purpose` of a breadth and depth check. The check is recorded
/// with the question events; this purpose is what separates it on read.
pub const BREADTH_DEPTH_CHECK_PURPOSE: &str = "breadth-depth-check";

pub fn decide_breadth_depth_check(
    state: &AiSessionState,
    command: AskQuestion,
    admission: &AdmittedModelCall,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    decide_session_output(
        state,
        command,
        admission,
        ModelCallKind::BreadthDepthCheck,
        BREADTH_DEPTH_CHECK_PURPOSE,
    )
}

/// `EvidenceUsed.purpose` of an AI wording clarification. The suggestion is
/// recorded with the question events; this purpose is what separates it on read.
pub const WORDING_CLARIFICATION_PURPOSE: &str = "wording-clarification";

pub fn decide_wording_clarification(
    state: &AiSessionState,
    command: AskQuestion,
    admission: &AdmittedModelCall,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    decide_session_output(
        state,
        command,
        admission,
        ModelCallKind::WordingClarification,
        WORDING_CLARIFICATION_PURPOSE,
    )
}

/// Provider `purpose` of an AI expert recipient suggestion. The call is
/// admitted against the session budget and records nothing else: its output
/// is returned to the requester only and never stored.
pub const EXPERT_SUGGESTION_PURPOSE: &str = "expert-recipient-suggestion";

/// `EvidenceUsed.purpose` of a private AI claim draft proposal.
pub const CLAIM_DRAFT_PROPOSAL_PURPOSE: &str = "claim-draft-proposal";

pub fn decide_claim_draft(
    state: &AiSessionState,
    command: AskQuestion,
    admission: &AdmittedModelCall,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    decide_session_output(
        state,
        command,
        admission,
        ModelCallKind::ClaimDraftProposal,
        CLAIM_DRAFT_PROPOSAL_PURPOSE,
    )
}

/// `EvidenceUsed.purpose` of one automatic question's generated output. It is
/// private session output, not an ordinary question and answer.
pub const AUTOMATIC_QUESTION_PURPOSE: &str = "automatic-question";

pub fn decide_automatic_question_output(
    state: &AiSessionState,
    command: AskQuestion,
    admission: &AdmittedModelCall,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    decide_session_output(
        state,
        command,
        admission,
        ModelCallKind::AutomaticQuestions,
        AUTOMATIC_QUESTION_PURPOSE,
    )
}

/// `EvidenceUsed.purpose` of one automatic answer review's generated output.
/// Private session output, never an ordinary question and answer.
pub const AUTOMATIC_ANSWER_REVIEW_PURPOSE: &str = "automatic-answer-review";

/// Record an automatic answer review's output under its own admitted call. No
/// debit: the admission already took the single use.
pub fn decide_automatic_answer_review_output(
    state: &AiSessionState,
    command: AskQuestion,
    admission: &AdmittedModelCall,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    decide_session_output(
        state,
        command,
        admission,
        ModelCallKind::AutomaticAnswerReview,
        AUTOMATIC_ANSWER_REVIEW_PURPOSE,
    )
}

/// `EvidenceUsed.purpose` of one automatic context check's generated output.
pub const AUTOMATIC_CONTEXT_CHECK_PURPOSE: &str = "automatic-context-check";

/// Record an automatic context check's output under its own admitted call. No
/// debit: the admission already took the single use.
pub fn decide_automatic_context_check_output(
    state: &AiSessionState,
    command: AskQuestion,
    admission: &AdmittedModelCall,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    decide_session_output(
        state,
        command,
        admission,
        ModelCallKind::AutomaticContextCheck,
        AUTOMATIC_CONTEXT_CHECK_PURPOSE,
    )
}

/// The question events of a modeless session output recorded under its own
/// `EvidenceUsed.purpose`, linked to its admitted call.
fn decide_session_output(
    state: &AiSessionState,
    mut command: AskQuestion,
    admission: &AdmittedModelCall,
    kind: ModelCallKind,
    purpose: &str,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    command.facilitation_mode = None;
    decide_admitted_output(state, command, admission, kind, purpose)
}

/// Record the owner's private key-question set. Only the owner may adopt; the
/// question limit and a paused session are not consulted because no model call
/// is made.
pub fn decide_adopt_key_questions(
    state: &AiSessionState,
    command: AdoptKeyQuestions,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if command.session_id != state.session_id {
        return Err(AiSessionError::SessionMissing);
    }
    if command.owner_id != state.owner_id {
        return Err(AiSessionError::OwnerMismatch);
    }
    let mut proposals = std::collections::BTreeSet::new();
    let valid = !command.questions.is_empty()
        && command.questions.len() <= MAX_ADOPTED_KEY_QUESTIONS
        && command.source.version != 0
        && command.questions.iter().all(|question| {
            question.proposal != 0
                && proposals.insert(question.proposal)
                && question.question.version != 0
                && question.misunderstandings.len() <= MAX_KEY_QUESTION_MISUNDERSTANDINGS
                && question.misunderstandings.iter().all(|m| m.version != 0)
        });
    if !valid {
        return Err(AiSessionError::InvalidKeyQuestions);
    }
    Ok(vec![AiSessionEvent::KeyQuestionsAdopted {
        session_id: state.session_id,
        owner_id: state.owner_id,
        set_id: command.set_id,
        source: command.source,
        topic_version: command.topic_version,
        questions: command.questions,
    }])
}

pub fn decide_raise_limit(
    state: &AiSessionState,
    command: RaiseQuestionLimit,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if command.new_limit <= state.questions_used || command.new_limit <= state.question_limit {
        return Err(AiSessionError::InvalidIncrease);
    }
    Ok(vec![AiSessionEvent::QuestionLimitRaised {
        session_id: state.session_id,
        new_limit: command.new_limit,
    }])
}

pub fn decide_resume(
    state: &AiSessionState,
    command: ResumeAiSession,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if state.owner_id != command.owner_id {
        return Err(AiSessionError::OwnerMismatch);
    }
    if command.session_id != state.session_id {
        return Err(AiSessionError::SessionMissing);
    }
    if state.questions_used >= state.question_limit {
        return Err(AiSessionError::BudgetExhausted);
    }
    Ok(vec![AiSessionEvent::AiSessionResumed {
        session_id: state.session_id,
        owner_id: state.owner_id,
    }])
}

pub fn evolve(state: &mut Option<AiSessionState>, event: &AiSessionEvent) {
    match event {
        AiSessionEvent::SessionOpened {
            session_id,
            topic_id,
            owner_id,
            title,
            purpose,
            question_limit,
        } => {
            *state = Some(AiSessionState {
                session_id: *session_id,
                topic_id: *topic_id,
                owner_id: *owner_id,
                title: title.clone(),
                purpose: purpose.clone(),
                question_limit: *question_limit,
                questions_used: 0,
                exhausted: false,
                resumed: false,
            })
        }
        AiSessionEvent::QuestionBudgetDebited { used, .. }
        | AiSessionEvent::ModelCallAdmitted(AdmittedModelCall { used, .. }) => {
            if let Some(value) = state {
                value.questions_used = *used;
                value.resumed = false;
            }
        }
        AiSessionEvent::QuestionBudgetExhausted { .. } => {
            if let Some(value) = state {
                value.exhausted = true;
                value.resumed = false;
            }
        }
        AiSessionEvent::QuestionLimitRaised { new_limit, .. } => {
            if let Some(value) = state {
                value.question_limit = *new_limit;
            }
        }
        AiSessionEvent::AiSessionResumed { .. } => {
            if let Some(value) = state {
                value.exhausted = false;
                value.resumed = true;
            }
        }
        AiSessionEvent::QuestionAnswered { .. }
        | AiSessionEvent::InsightRecorded { .. }
        | AiSessionEvent::SummaryComposed { .. }
        | AiSessionEvent::EvidenceUsed { .. }
        | AiSessionEvent::ExpertRequestRecorded { .. }
        | AiSessionEvent::ExpertRequestDispatched { .. }
        | AiSessionEvent::KeyQuestionsAdopted { .. }
        | AiSessionEvent::ModelCallOutputRecorded { .. }
        | AiSessionEvent::AutomaticRun(_) => {}
    }
}

impl CanonicalEncode for AiSessionEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::InsightRecorded {
                session_id,
                owner_id,
                insight_id,
                body,
            } => {
                enc.begin_map();
                enc.field("body", body);
                enc.field("event_type", "InsightRecorded");
                enc.field("insight_id", insight_id);
                enc.field("owner_id", owner_id);
                enc.field("session_id", session_id);
                enc.finish_map();
            }
            Self::SummaryComposed {
                session_id,
                owner_id,
                summary_id,
                turns,
                materials,
                output,
            } => {
                enc.begin_map();
                enc.field("event_type", "SummaryComposed");
                enc.field("materials", materials);
                enc.field("output", output);
                enc.field("owner_id", owner_id);
                enc.field("session_id", session_id);
                enc.field("summary_id", summary_id);
                enc.field("turns", turns);
                enc.finish_map();
            }
            Self::SessionOpened {
                session_id,
                topic_id,
                owner_id,
                title,
                purpose,
                question_limit,
            } => {
                enc.begin_map();
                enc.field("event_type", "SessionOpened");
                enc.field("owner_id", owner_id);
                enc.field("purpose", purpose);
                enc.field("question_limit", question_limit);
                enc.field("session_id", session_id);
                enc.field("title", title);
                enc.field("topic_id", topic_id);
                enc.finish_map();
            }
            Self::QuestionAnswered {
                session_id,
                owner_id,
                question,
                answer,
            } => {
                enc.begin_map();
                enc.field("answer", answer);
                enc.field("event_type", "QuestionAnswered");
                enc.field("owner_id", owner_id);
                enc.field("question", question);
                enc.field("session_id", session_id);
                enc.finish_map();
            }
            Self::EvidenceUsed {
                output_id,
                purpose,
                recipient_id,
                model_id,
                assembly_version,
                used_content,
                used_event_ids,
                authorization_position,
                excluded_count,
                excluded_reason,
                facilitation_mode,
            } => {
                enc.begin_map();
                enc.field("assembly_version", assembly_version);
                enc.field("authorization_position", authorization_position);
                enc.field("event_type", "EvidenceUsed");
                enc.field("excluded_count", excluded_count);
                enc.field("excluded_reason", excluded_reason);
                enc.field("facilitation_mode", facilitation_mode);
                enc.field("model_id", model_id);
                enc.field("output_id", output_id);
                enc.field("purpose", purpose);
                enc.field("recipient_id", recipient_id);
                enc.field("used_content", used_content);
                enc.field("used_event_ids", used_event_ids);
                enc.finish_map();
            }
            Self::QuestionBudgetDebited { session_id, used } => {
                enc.begin_map();
                enc.field("event_type", "QuestionBudgetDebited");
                enc.field("session_id", session_id);
                enc.field("used", used);
                enc.finish_map();
            }
            Self::QuestionBudgetExhausted { session_id } => {
                enc.begin_map();
                enc.field("event_type", "QuestionBudgetExhausted");
                enc.field("session_id", session_id);
                enc.finish_map();
            }
            Self::QuestionLimitRaised {
                session_id,
                new_limit,
            } => {
                enc.begin_map();
                enc.field("event_type", "QuestionLimitRaised");
                enc.field("new_limit", new_limit);
                enc.field("session_id", session_id);
                enc.finish_map();
            }
            Self::AiSessionResumed {
                session_id,
                owner_id,
            } => {
                enc.begin_map();
                enc.field("event_type", "AiSessionResumed");
                enc.field("owner_id", owner_id);
                enc.field("session_id", session_id);
                enc.finish_map();
            }
            Self::ExpertRequestRecorded {
                session_id,
                owner_id,
                request_id,
                topic_id,
                recipient_id,
                question,
                reason,
                scope,
                context_topic_version,
                source_turn_id,
            } => {
                enc.begin_map();
                enc.field("context_topic_version", context_topic_version);
                enc.field("event_type", "ExpertRequestRecorded");
                enc.field("owner_id", owner_id);
                enc.field("question", question);
                enc.field("reason", reason);
                enc.field("recipient_id", recipient_id);
                enc.field("request_id", request_id);
                enc.field("scope", scope);
                enc.field("session_id", session_id);
                enc.field("source_turn_id", source_turn_id);
                enc.field("topic_id", topic_id);
                enc.finish_map();
            }
            Self::ExpertRequestDispatched {
                session_id,
                request_id,
            } => {
                enc.begin_map();
                enc.field("event_type", "ExpertRequestDispatched");
                enc.field("request_id", request_id);
                enc.field("session_id", session_id);
                enc.finish_map();
            }
            Self::KeyQuestionsAdopted {
                session_id,
                owner_id,
                set_id,
                source,
                topic_version,
                questions,
            } => {
                enc.begin_map();
                enc.field("event_type", "KeyQuestionsAdopted");
                enc.field("owner_id", owner_id);
                enc.field("questions", questions);
                enc.field("session_id", session_id);
                enc.field("set_id", set_id);
                enc.field("source", source);
                enc.field("topic_version", topic_version);
                enc.finish_map();
            }
            Self::ModelCallAdmitted(AdmittedModelCall {
                session_id,
                call_id,
                command_id,
                kind,
                run_id,
                used,
            }) => {
                enc.begin_map();
                enc.field("call_id", call_id);
                enc.field("command_id", command_id);
                enc.field("event_type", "ModelCallAdmitted");
                enc.field("kind", kind);
                enc.field("run_id", run_id);
                enc.field("session_id", session_id);
                enc.field("used", used);
                enc.finish_map();
            }
            Self::ModelCallOutputRecorded {
                session_id,
                call_id,
                output_id,
            } => {
                enc.begin_map();
                enc.field("call_id", call_id);
                enc.field("event_type", "ModelCallOutputRecorded");
                enc.field("output_id", output_id);
                enc.field("session_id", session_id);
                enc.finish_map();
            }
            Self::AutomaticRun(event) => event.encode(enc),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state(limit: u32) -> AiSessionState {
        AiSessionState {
            session_id: Uuid::from_u128(1),
            topic_id: Uuid::from_u128(2),
            owner_id: Uuid::from_u128(3),
            title: ContentRef {
                content_id: Uuid::from_u128(4),
                version: 1,
            },
            purpose: ContentRef {
                content_id: Uuid::from_u128(5),
                version: 1,
            },
            question_limit: limit,
            questions_used: 0,
            exhausted: false,
            resumed: false,
        }
    }
    fn admit(state: &AiSessionState, kind: ModelCallKind) -> Vec<AiSessionEvent> {
        decide_admit_model_call(
            state,
            state.owner_id,
            Uuid::from_u128(50),
            Uuid::from_u128(51),
            kind,
            None,
        )
        .unwrap_or_default()
    }
    fn fold(state: &AiSessionState, events: &[AiSessionEvent]) -> AiSessionState {
        let mut folded = Some(state.clone());
        for event in events {
            evolve(&mut folded, event);
        }
        folded.unwrap_or_else(|| state.clone())
    }
    fn question_for(state: &AiSessionState) -> AskQuestion {
        AskQuestion {
            session_id: state.session_id,
            owner_id: state.owner_id,
            question: state.title.clone(),
            answer: state.purpose.clone(),
            used_content: vec![state.title.clone()],
            used_event_ids: vec![],
            model_id: "model".into(),
            assembly_version: "thin-v1".into(),
            authorization_position: 42,
            excluded_count: 0,
            excluded_reason: "none".into(),
            facilitation_mode: None,
        }
    }
    #[test]
    fn commands_fail_closed_for_budget_and_wrong_owner() {
        let initial = state(1);
        let question = question_for(&initial);
        let events = admit(&initial, ModelCallKind::PrivateQuestion);
        assert!(matches!(
            events.as_slice(),
            [
                AiSessionEvent::ModelCallAdmitted(AdmittedModelCall { used: 1, .. }),
                AiSessionEvent::QuestionBudgetExhausted { .. }
            ]
        ));
        let exhausted = fold(&initial, &events);
        assert_eq!(
            decide_admit_model_call(
                &exhausted,
                exhausted.owner_id,
                Uuid::from_u128(52),
                Uuid::from_u128(53),
                ModelCallKind::PrivateQuestion,
                None
            ),
            Err(AiSessionError::BudgetExhausted)
        );
        // The last admitted call still completes after it exhausted the session.
        assert!(
            AdmittedModelCall::from_events(&events).is_some_and(|admission| decide_ask(
                &exhausted,
                question.clone(),
                &admission
            )
            .is_ok())
        );
        let raised = decide_raise_limit(
            &exhausted,
            RaiseQuestionLimit {
                session_id: exhausted.session_id,
                new_limit: 2,
            },
        )
        .unwrap_or_default();
        let raised_state = fold(&exhausted, &raised);
        assert!(matches!(
            decide_resume(
                &raised_state,
                ResumeAiSession {
                    session_id: raised_state.session_id,
                    owner_id: Uuid::from_u128(9)
                }
            ),
            Err(AiSessionError::OwnerMismatch)
        ));
        let resumed = decide_resume(
            &raised_state,
            ResumeAiSession {
                session_id: raised_state.session_id,
                owner_id: raised_state.owner_id,
            },
        )
        .unwrap_or_default();
        let active = fold(&raised_state, &resumed);
        assert!(decide_admit_model_call(
            &active,
            active.owner_id,
            Uuid::from_u128(54),
            Uuid::from_u128(55),
            ModelCallKind::PrivateQuestion,
            None
        )
        .is_ok());
    }

    #[test]
    fn wording_clarification_is_a_modeless_ask_with_its_own_purpose() {
        let initial = state(2);
        let mut question = question_for(&initial);
        question.facilitation_mode = Some("clarification".into());
        let admitted = admit(&initial, ModelCallKind::WordingClarification);
        assert!(matches!(
            admitted.as_slice(),
            [AiSessionEvent::ModelCallAdmitted(AdmittedModelCall {
                kind: ModelCallKind::WordingClarification,
                ..
            })]
        ));
        let Some(wording) = AdmittedModelCall::from_events(&admitted) else {
            return;
        };
        let private = AdmittedModelCall {
            kind: ModelCallKind::PrivateQuestion,
            ..wording
        };
        let mut asked = decide_ask(
            &initial,
            AskQuestion {
                facilitation_mode: None,
                ..question.clone()
            },
            &private,
        )
        .unwrap_or_default();
        if let Some(AiSessionEvent::EvidenceUsed { purpose, .. }) = asked.get_mut(1) {
            *purpose = WORDING_CLARIFICATION_PURPOSE.to_owned();
        }
        assert_eq!(
            decide_wording_clarification(&initial, question.clone(), &wording),
            Ok(asked)
        );
        // An admission for another feature is refused.
        assert_eq!(
            decide_wording_clarification(&initial, question, &private),
            Err(AiSessionError::AdmissionMismatch)
        );
    }
}
