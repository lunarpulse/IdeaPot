// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Private automatic question runs: the owner explicitly starts a run, the AI
//! proposes one question at a time for that owner alone, the owner answers,
//! and an answer in an active run permits the next question. Nothing here
//! restarts, retries or resumes a run by itself, and nothing here writes a
//! human state: a run is only session-private facts and contents.
//!
//! # Records
//!
//! A generated question is the ordinary question events under
//! `EvidenceUsed.purpose = AUTOMATIC_QUESTION_PURPOSE`: the question content is
//! the displayed question and the answer content is the generated reason (and
//! the evidence output). The same batch carries the run's `QuestionProposed`.
//! An answer review or a context check is recorded the same way under its own
//! purpose, with the run's `StepRecorded`.
//! A run's `Started` (and a human answer's events) are committed with, or
//! before, the first call's atomic admission; each later step of the same
//! command is admitted on its own and debited one unit before it starts.
//! Every error after a positive admission keeps the debit and is a typed
//! charged error. A charged failure closes a still-generating run as
//! interrupted, so only a new explicit start can ask again. A step refused
//! for the budget is recorded as the run's next check and ends the run
//! exhausted; a new explicit start continues from that step.

use super::data_processing::{MODEL_PROVIDER, MODEL_PURPOSE};
use std::collections::BTreeSet;

use super::access::AccessService;
use super::ai_impact::AiImpact;
use super::ai_session::{
    decode_result, map_commit, principal_id, record, AiSessionCommandError, AiSessionCommandPorts,
    AiSessionModelPorts, AiSessionResult,
};
use super::context_assembler::{
    AutomaticAnswerReviewInput, AutomaticContextCheckInput, AutomaticExchange, AutomaticNote,
    AutomaticOffer, AutomaticQuestionInput, ContextAssembler,
    AUTOMATIC_ANSWER_REVIEW_ASSEMBLY_VERSION, AUTOMATIC_CONTEXT_CHECK_ASSEMBLY_VERSION,
    AUTOMATIC_QUESTION_ASSEMBLY_VERSION,
};
use super::existing_evidence::{self, EvidenceOffer};
use super::model_admission::{call_model, charged, ModelCallSlot};
use super::reuse_candidates::{normalize_question, ReuseCandidates};
use super::workbench::Fold;
use crate::ports::ai_session::{AutomaticAnswerReview, AutomaticContextCheck};
use crate::AnswerLanguage;
use crate::{
    ports::{
        AccessReadPort, AiSessionReadPort, CommitBatch, ContentWrite, ExpectedStreamVersion,
        IdempotencyKey, IdempotencyRecord, JobProgress, ModelRequest, TopicSnapshotGuard,
    },
    AccessResult, ActorKind, AiSessionEvent, AiSessionState, AiSessionView, AskQuestion,
    ContentRef, DataProcessingApprovalSet, DomainEvent, LedgerReaderPort, Principal,
    TopicAccessSnapshot, Uuid, WorkbenchSnapshot,
};
use ideapot_domain::ai_session::{
    budget_block, decide_automatic_answer_review_output, decide_automatic_context_check_output,
    decide_automatic_question_output, AdmittedModelCall, BudgetBlock, ModelCallKind,
    AUTOMATIC_ANSWER_REVIEW_PURPOSE, AUTOMATIC_CONTEXT_CHECK_PURPOSE, AUTOMATIC_QUESTION_PURPOSE,
};
use ideapot_domain::automatic_questions::{
    decide_continue, decide_cover_question, decide_end, decide_propose_question,
    decide_record_answer, decide_record_check_target, decide_record_step, decide_reuse_answer,
    decide_start, decide_stop, AutomaticAnswer, AutomaticQuestionState, AutomaticRunEnd,
    AutomaticRunError, AutomaticRunEvent, AutomaticRunState, AutomaticRunStatus,
    AutomaticRunsState, CheckStep, CheckTarget, CoveringEvidence,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    AiStaleReasonWire, AutomaticQuestionWire, AutomaticRunStatusWire, AutomaticRunWire,
    CheckStepWire, CoveredByWire, JobKindWire, ProgressStageWire,
};

/// Longest human answer, in characters.
const MAX_ANSWER_CHARS: usize = 4000;
/// Longest generated question, in characters.
const MAX_QUESTION_CHARS: usize = 1000;
/// Longest generated reason, in characters.
const MAX_REASON_CHARS: usize = 2000;
/// Longest settled, open or finding item of a step output, in characters.
const MAX_ITEM_CHARS: usize = 500;
/// Most items kept per list of a step output.
const MAX_ITEMS: usize = 8;

/// Ports of one automatic run command: the model-calling ports and the ledger
/// the 4.3 reuse judgment reads.
#[derive(Clone, Copy)]
pub struct AutomaticQuestionPorts<'a> {
    pub model: AiSessionModelPorts<'a>,
    pub ledger: &'a dyn LedgerReaderPort,
}

/// The owner's explicit start of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartAutomaticQuestionsRequest<'a> {
    pub session_id: Uuid,
    pub command_id: Uuid,
    pub model_id: &'a str,
    pub input_budget: Option<u32>,
    /// The screen language, read when the command first runs; never part of
    /// the command's digest.
    pub answer_language: crate::AnswerLanguage,
}

/// The owner's answer to one open question of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerAutomaticQuestionRequest<'a> {
    pub session_id: Uuid,
    pub run_id: Uuid,
    pub question_id: Uuid,
    pub command_id: Uuid,
    pub answer: String,
    pub model_id: &'a str,
    pub input_budget: Option<u32>,
    /// The screen language, read when the command first runs; never part of
    /// the command's digest.
    pub answer_language: crate::AnswerLanguage,
}

/// The owner's stop of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopAutomaticQuestionsRequest {
    pub session_id: Uuid,
    pub run_id: Uuid,
    pub command_id: Uuid,
}

fn run_error(error: AutomaticRunError) -> AiSessionCommandError {
    match error {
        AutomaticRunError::RunMissing
        | AutomaticRunError::OwnerMismatch
        | AutomaticRunError::SessionMismatch
        | AutomaticRunError::QuestionMissing => AiSessionCommandError::NotFound,
        AutomaticRunError::VersionMismatch
        | AutomaticRunError::RunAlreadyStarted
        | AutomaticRunError::RunNotActive
        | AutomaticRunError::QuestionPending
        | AutomaticRunError::QuestionAlreadyAnswered
        | AutomaticRunError::DuplicateQuestion
        | AutomaticRunError::StepInvalid
        | AutomaticRunError::StepAlreadyRecorded
        | AutomaticRunError::CheckTargetInvalid
        | AutomaticRunError::CheckTargetAlreadyRecorded
        | AutomaticRunError::CheckTargetRecorded
        | AutomaticRunError::ContinuationInvalid
        | AutomaticRunError::CoverInvalid => AiSessionCommandError::Conflict,
    }
}

fn runs_state(view: &AiSessionView) -> AutomaticRunsState {
    AutomaticRunsState {
        runs: view
            .automatic_runs
            .iter()
            .map(|run| (run.state.run_id, run.state.clone()))
            .collect(),
    }
}

fn require_person(principal: &Principal) -> Result<(), AiSessionCommandError> {
    if principal.actor.kind == ActorKind::Human {
        Ok(())
    } else {
        Err(AiSessionCommandError::Invalid(
            ideapot_wire::MessageCodeWire::PersonRequired,
        ))
    }
}

fn key_for(owner: Uuid, command_type: &str, session_id: Uuid, command_id: Uuid) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: owner,
        command_type: command_type.into(),
        scope_marker: session_id.to_string(),
        key: command_id,
    }
}

fn digest(tag: &str, ids: &[Uuid], text: Option<&str>) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(tag.as_bytes());
    for id in ids {
        hash.update(id.as_bytes());
    }
    if let Some(text) = text {
        hash.update((text.len() as u64).to_be_bytes());
        hash.update(text.as_bytes());
    }
    hash.finalize().into()
}

/// Stored multi-line text: line breaks become `\n`, tabs spaces, the text is
/// trimmed. `None` when another control character remains, or the text is
/// empty or too long.
fn clean_text(text: &str, max_chars: usize) -> Option<String> {
    let mut normalized = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                normalized.push('\n');
            }
            '\t' => normalized.push(' '),
            '\n' => normalized.push('\n'),
            c if c.is_control() => return None,
            c => normalized.push(c),
        }
    }
    let trimmed = normalized.trim();
    (!trimmed.is_empty() && trimmed.chars().count() <= max_chars).then(|| trimmed.to_owned())
}

fn is_charged(error: &AiSessionCommandError) -> bool {
    matches!(
        error,
        AiSessionCommandError::CallInterrupted
            | AiSessionCommandError::CallConflict
            | AiSessionCommandError::CallDenied
            | AiSessionCommandError::CallUnavailable
    )
}

struct Authorized {
    topic_snapshot: TopicAccessSnapshot,
    access: AccessResult,
}

/// The session owner's current access to the session's topic. Anything else
/// is a plain `NotFound`.
async fn authorize(
    reader: &dyn AiSessionReadPort,
    owner: Uuid,
    session_id: Uuid,
) -> Result<Authorized, AiSessionCommandError> {
    let (state, _) = reader
        .session_facts(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let topic_snapshot = reader
        .topic_access_snapshot(state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let access = AccessService::<dyn AccessReadPort>::session_decision(
        owner,
        &topic_snapshot,
        state.owner_id,
    );
    if !access.allowed || state.owner_id != owner {
        return Err(AiSessionCommandError::NotFound);
    }
    Ok(Authorized {
        topic_snapshot,
        access,
    })
}

fn result_of(state: &AiSessionState, used: u32) -> AiSessionResult {
    AiSessionResult {
        session_id: state.session_id,
        topic_id: state.topic_id,
        remaining: state.question_limit.saturating_sub(used),
        answer: None,
        facilitation_mode: None,
        cursor: String::new(),
    }
}

/// Closes a still-generating run as interrupted, best effort. Used only after
/// a charged failure (or an exact retry of one): the typed error is already
/// the caller's answer, and a failed close leaves the run for the owner's own
/// stop. Never calls the model and writes no human state.
async fn interrupt_run(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    owner: Uuid,
    session_id: Uuid,
    run_id: Uuid,
    command_id: Uuid,
) {
    let Ok(Some(view)) = ports.reader.session_content(session_id).await else {
        return;
    };
    let runs = runs_state(&view);
    let Some(run) = runs.run(run_id) else {
        return;
    };
    if run.status != AutomaticRunStatus::Generating {
        return;
    }
    let Ok(events) = decide_end(
        &runs,
        session_id,
        run_id,
        owner,
        AutomaticRunEnd::Interrupted,
    ) else {
        return;
    };
    let Ok(result_bytes) = serde_json::to_vec(&result_of(&view.state, view.state.questions_used))
    else {
        return;
    };
    let recorded = events
        .into_iter()
        .map(|event| {
            record(
                DomainEvent::AiSession(AiSessionEvent::AutomaticRun(event)),
                principal,
                session_id,
                ports.ids,
                ports.clock,
                command_id,
            )
        })
        .collect();
    let _ = ports
        .commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: session_id,
                version: view.version,
            }],
            events: recorded,
            content_writes: vec![],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: key_for(owner, "AutomaticQuestionsInterrupt", session_id, command_id),
                request_digest: digest("automatic-interrupt-v1", &[session_id, run_id], None),
                result_bytes,
            },
        })
        .await;
}

/// The admission key of one step of a root command: the next question keeps
/// the root call key, every other step appends its name to the command type.
fn step_call_key(root: &IdempotencyKey, step: CheckStep) -> IdempotencyKey {
    match step {
        CheckStep::NextQuestion => root.clone(),
        CheckStep::AnswerReview | CheckStep::ContextCheck => IdempotencyKey {
            command_type: format!("{}{}", root.command_type, step_name(step)),
            ..root.clone()
        },
    }
}

/// The key under which a review or scope check commits its recorded output;
/// its receipt is what says that the step is recorded in full.
fn step_record_key(root: &IdempotencyKey, step: CheckStep) -> IdempotencyKey {
    let call = step_call_key(root, step);
    IdempotencyKey {
        command_type: format!("{}Record", call.command_type),
        ..call
    }
}

fn step_name(step: CheckStep) -> &'static str {
    match step {
        CheckStep::AnswerReview => "AnswerReview",
        CheckStep::ContextCheck => "ContextCheck",
        CheckStep::NextQuestion => "NextQuestion",
    }
}

fn step_job(step: CheckStep) -> JobKindWire {
    match step {
        CheckStep::AnswerReview => JobKindWire::AutomaticAnswerReview,
        CheckStep::ContextCheck => JobKindWire::AutomaticContextCheck,
        CheckStep::NextQuestion => JobKindWire::AutomaticQuestions,
    }
}

fn step_kind(step: CheckStep) -> ModelCallKind {
    match step {
        CheckStep::AnswerReview => ModelCallKind::AutomaticAnswerReview,
        CheckStep::ContextCheck => ModelCallKind::AutomaticContextCheck,
        CheckStep::NextQuestion => ModelCallKind::AutomaticQuestions,
    }
}

fn step_purpose(step: CheckStep) -> &'static str {
    match step {
        CheckStep::AnswerReview => AUTOMATIC_ANSWER_REVIEW_PURPOSE,
        CheckStep::ContextCheck => AUTOMATIC_CONTEXT_CHECK_PURPOSE,
        CheckStep::NextQuestion => AUTOMATIC_QUESTION_PURPOSE,
    }
}

fn step_assembly_version(step: CheckStep) -> &'static str {
    match step {
        CheckStep::AnswerReview => AUTOMATIC_ANSWER_REVIEW_ASSEMBLY_VERSION,
        CheckStep::ContextCheck => AUTOMATIC_CONTEXT_CHECK_ASSEMBLY_VERSION,
        CheckStep::NextQuestion => AUTOMATIC_QUESTION_ASSEMBLY_VERSION,
    }
}

/// Fails closed when a call of this command was already admitted: it was
/// charged and its provider outcome is unknown, so it is never re-sent. The
/// next-question call, and a review or scope check whose recorded step is
/// missing, count; a step recorded in full is only skipped. An exact retry also
/// closes the run it belonged to when that run is still waiting for a result.
/// Returns the run of a fully recorded earlier step, so a retried start takes
/// up its own run again.
async fn refuse_if_admitted(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    owner: Uuid,
    root_call_key: &IdempotencyKey,
    request_digest: [u8; 32],
    session_id: Uuid,
    run_hint: Option<Uuid>,
) -> Result<Option<Uuid>, AiSessionCommandError> {
    let mut resumed = None;
    for step in [
        CheckStep::AnswerReview,
        CheckStep::ContextCheck,
        CheckStep::NextQuestion,
    ] {
        let call_key = step_call_key(root_call_key, step);
        let Some(receipt) = ports
            .commit
            .lookup_idempotent(&call_key, request_digest)
            .await
            .map_err(map_commit)?
        else {
            continue;
        };
        let run = serde_json::from_slice::<AdmittedModelCall>(&receipt.result_bytes)
            .ok()
            .and_then(|admitted| admitted.run_id)
            .or(run_hint);
        if step != CheckStep::NextQuestion
            && ports
                .commit
                .lookup_idempotent(&step_record_key(root_call_key, step), request_digest)
                .await
                .map_err(map_commit)?
                .is_some()
        {
            resumed = run.or(resumed);
            continue;
        }
        if let Some(run_id) = run {
            interrupt_run(ports, principal, owner, session_id, run_id, call_key.key).await;
        }
        return Err(AiSessionCommandError::CallInterrupted);
    }
    Ok(resumed)
}

#[derive(Clone, Copy)]
enum RunKind {
    Start,
    Continue(Uuid),
}

struct Generation<'a> {
    session_id: Uuid,
    command_id: Uuid,
    model_id: &'a str,
    input_budget: u32,
    answer_language: AnswerLanguage,
    key: IdempotencyKey,
    call_key: IdempotencyKey,
    digest: [u8; 32],
    kind: RunKind,
    auth: Authorized,
}

/// Starts a run: one admission (with the run's `Started` in the same atomic
/// batch), one provider call, one private question. The person and ownership
/// checks precede every write; a replay is served only after the requester was
/// judged. An admitted call is never re-sent.
pub async fn start_automatic_questions_with_progress(
    ports: &AutomaticQuestionPorts<'_>,
    principal: &Principal,
    request: StartAutomaticQuestionsRequest<'_>,
    progress: &dyn JobProgress,
) -> Result<AiSessionResult, AiSessionCommandError> {
    let StartAutomaticQuestionsRequest {
        session_id,
        command_id,
        model_id,
        input_budget,
        answer_language,
    } = request;
    let owner = principal_id(principal)?;
    require_person(principal)?;
    let key = key_for(owner, "AutomaticQuestionsStart", session_id, command_id);
    let call_key = IdempotencyKey {
        command_type: "AutomaticQuestionsStartModelCall".into(),
        ..key.clone()
    };
    let request_digest = digest("automatic-start-v1", &[session_id], None);
    let _command_guard = ports
        .model
        .commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    let auth = authorize(ports.model.reader, owner, session_id).await?;
    if let Some(receipt) = ports
        .model
        .commit
        .lookup_idempotent(&key, request_digest)
        .await
        .map_err(map_commit)?
    {
        return decode_result(
            receipt.result_bytes,
            receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
        );
    }
    let resumed = refuse_if_admitted(
        &ports.model,
        principal,
        owner,
        &call_key,
        request_digest,
        session_id,
        None,
    )
    .await?;
    let input_budget = input_budget
        .filter(|budget| *budget > 0)
        .ok_or(AiSessionCommandError::Denied)?;
    generate(
        ports,
        principal,
        owner,
        Generation {
            session_id,
            command_id,
            model_id,
            input_budget,
            answer_language,
            key,
            call_key,
            digest: request_digest,
            kind: resumed.map_or(RunKind::Start, RunKind::Continue),
            auth,
        },
        progress,
    )
    .await
}

/// Records the owner's answer to one open question and, when the run is still
/// active, asks the next one. The answer is committed on its own first (and
/// needs no model, approval or budget), so a refusal before the provider call
/// never loses it; an exact retry then goes straight on to the call. An
/// exhausted run records the answer and nothing more, and an answer sent
/// with no input budget is saved and closes the run as interrupted. Stale or revoked
/// questions are not answerable as current.
pub async fn answer_automatic_question_with_progress(
    ports: &AutomaticQuestionPorts<'_>,
    principal: &Principal,
    request: AnswerAutomaticQuestionRequest<'_>,
    progress: &dyn JobProgress,
) -> Result<AiSessionResult, AiSessionCommandError> {
    let AnswerAutomaticQuestionRequest {
        session_id,
        run_id,
        question_id,
        command_id,
        answer,
        model_id,
        input_budget,
        answer_language,
    } = request;
    let model = &ports.model;
    let owner = principal_id(principal)?;
    require_person(principal)?;
    let answer = clean_text(&answer, MAX_ANSWER_CHARS).ok_or({
        AiSessionCommandError::Invalid(ideapot_wire::MessageCodeWire::Required {
            field: ideapot_wire::RefusalFieldWire::Answer,
        })
    })?;
    let key = key_for(owner, "AutomaticQuestionAnswer", session_id, command_id);
    let call_key = IdempotencyKey {
        command_type: "AutomaticQuestionAnswerModelCall".into(),
        ..key.clone()
    };
    let request_digest = digest(
        "automatic-answer-v1",
        &[session_id, run_id, question_id],
        Some(&answer),
    );
    let _command_guard = model
        .commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    let auth = authorize(model.reader, owner, session_id).await?;
    if let Some(receipt) = model
        .commit
        .lookup_idempotent(&key, request_digest)
        .await
        .map_err(map_commit)?
    {
        return decode_result(
            receipt.result_bytes,
            receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
        );
    }
    refuse_if_admitted(
        model,
        principal,
        owner,
        &call_key,
        request_digest,
        session_id,
        Some(run_id),
    )
    .await?;
    let view = model
        .reader
        .session_content(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let runs = runs_state(&view);
    let run = runs
        .run(run_id)
        .filter(|run| run.owner_id == owner && run.session_id == session_id)
        .ok_or(AiSessionCommandError::NotFound)?;
    let (index, question) = run
        .questions
        .iter()
        .enumerate()
        .find(|(_, question)| question.question_id == question_id)
        .ok_or(AiSessionCommandError::NotFound)?;
    let stored = view
        .automatic_runs
        .iter()
        .find(|candidate| candidate.state.run_id == run_id)
        .and_then(|candidate| candidate.questions.get(index))
        .ok_or(AiSessionCommandError::Storage)?;
    // An answer already recorded continues only for the very command that
    // recorded it (its own durable record receipt, same digest): the same
    // words under another command id never authorize a second call.
    let recorded = match &question.answer {
        None => false,
        Some(AutomaticAnswer::Recorded(_)) if stored.answer.as_deref() == Some(answer.as_str()) => {
            let record_key = key_for(
                owner,
                "AutomaticQuestionAnswerRecord",
                session_id,
                command_id,
            );
            if model
                .commit
                .lookup_idempotent(&record_key, request_digest)
                .await
                .map_err(map_commit)?
                .is_none()
            {
                return Err(AiSessionCommandError::Conflict);
            }
            true
        }
        Some(_) => return Err(AiSessionCommandError::Conflict),
    };
    let will_call = if recorded {
        if run.status != AutomaticRunStatus::Generating {
            return Err(AiSessionCommandError::Conflict);
        }
        true
    } else {
        run.status.is_active()
    };
    let input_budget = input_budget.filter(|budget| *budget > 0);
    if recorded && input_budget.is_none() {
        return Err(AiSessionCommandError::Denied);
    }
    if !recorded {
        let snapshot = model
            .workbench
            .workbench_snapshot(view.state.topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        if snapshot.access.facts.version != auth.topic_snapshot.facts.version {
            return Err(AiSessionCommandError::Conflict);
        }
        let impact = AiImpact::evaluate(owner, &snapshot, &view);
        let output = view
            .automatic_question_outputs
            .iter()
            .find(|output| output.question_ref == question.question)
            .ok_or(AiSessionCommandError::Storage)?;
        let reasons = impact.stale(output.answer_ref.content_id);
        if revoked_questions(&view, &impact)
            .contains(&(output.question_ref.content_id, output.question_ref.version))
        {
            return Err(AiSessionCommandError::NotFound);
        }
        if !reasons.is_empty() {
            return Err(AiSessionCommandError::Conflict);
        }
        let answer_ref = ContentRef {
            content_id: model.ids.next_uuid(),
            version: 1,
        };
        let mut events = decide_record_answer(
            &runs,
            session_id,
            run_id,
            owner,
            run.topic_version,
            question_id,
            answer_ref.clone(),
        )
        .map_err(run_error)?;
        let end = if !will_call {
            None
        } else if input_budget.is_none() {
            // The answer is saved; with no input budget no next question can
            // be asked, so the run closes instead of stranding.
            Some(AutomaticRunEnd::Interrupted)
        } else if auth.topic_snapshot.facts.version != run.topic_version {
            Some(AutomaticRunEnd::Interrupted)
        } else if budget_block(&view.state).is_some() {
            Some(AutomaticRunEnd::Exhausted)
        } else {
            None
        };
        if let Some(status) = end {
            let mut after = runs.clone();
            for event in &events {
                after.apply(event).map_err(run_error)?;
            }
            if status == AutomaticRunEnd::Exhausted {
                // The review is the step the budget did not allow.
                let target = decide_record_check_target(
                    &after,
                    session_id,
                    run_id,
                    owner,
                    run.topic_version,
                    question_id,
                    CheckStep::AnswerReview,
                )
                .map_err(run_error)?;
                for event in &target {
                    after.apply(event).map_err(run_error)?;
                }
                events.extend(target);
            }
            events
                .extend(decide_end(&after, session_id, run_id, owner, status).map_err(run_error)?);
        }
        let finish = !will_call || end.is_some();
        if finish {
            progress
                .entered(
                    JobKindWire::AutomaticQuestions,
                    ProgressStageWire::Recording,
                )
                .await;
        }
        let result = result_of(&view.state, view.state.questions_used);
        let result_bytes =
            serde_json::to_vec(&result).map_err(|_| AiSessionCommandError::Storage)?;
        let batch_key = if finish {
            key.clone()
        } else {
            key_for(
                owner,
                "AutomaticQuestionAnswerRecord",
                session_id,
                command_id,
            )
        };
        let recorded_events = events
            .into_iter()
            .map(|event| {
                record(
                    DomainEvent::AiSession(AiSessionEvent::AutomaticRun(event)),
                    principal,
                    session_id,
                    model.ids,
                    model.clock,
                    command_id,
                )
            })
            .collect();
        let receipt = model
            .commit
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![
                    ExpectedStreamVersion {
                        stream_id: session_id,
                        version: view.version,
                    },
                    ExpectedStreamVersion {
                        stream_id: view.state.topic_id,
                        version: auth.topic_snapshot.facts.version,
                    },
                ],
                events: recorded_events,
                content_writes: vec![ContentWrite {
                    reference: answer_ref,
                    body: answer,
                }],
                attachment_writes: vec![],
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: batch_key,
                    request_digest,
                    result_bytes,
                },
            })
            .await
            .map_err(map_commit)?;
        if finish {
            return decode_result(
                receipt.result_bytes,
                receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
            );
        }
    }
    generate(
        ports,
        principal,
        owner,
        Generation {
            session_id,
            command_id,
            model_id,
            input_budget: input_budget.unwrap_or_default(),
            answer_language,
            key,
            call_key,
            digest: request_digest,
            kind: RunKind::Continue(run_id),
            auth,
        },
        progress,
    )
    .await
}

/// The owner's explicit stop of an active run. No model call and no approval
/// is needed; a stopped run never restarts. A concurrent question the run
/// admitted first still keeps its charge.
pub async fn stop_automatic_questions(
    ports: &AiSessionCommandPorts<'_>,
    principal: &Principal,
    request: StopAutomaticQuestionsRequest,
) -> Result<AiSessionResult, AiSessionCommandError> {
    let AiSessionCommandPorts {
        commit,
        reader,
        ids,
        clock,
    } = *ports;
    let StopAutomaticQuestionsRequest {
        session_id,
        run_id,
        command_id,
    } = request;
    let owner = principal_id(principal)?;
    require_person(principal)?;
    let key = key_for(owner, "AutomaticQuestionsStop", session_id, command_id);
    let request_digest = digest("automatic-stop-v1", &[session_id, run_id], None);
    let _guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    let auth = authorize(reader, owner, session_id).await?;
    if let Some(receipt) = commit
        .lookup_idempotent(&key, request_digest)
        .await
        .map_err(map_commit)?
    {
        return decode_result(
            receipt.result_bytes,
            receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
        );
    }
    let view = reader
        .session_content(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let runs = runs_state(&view);
    let events = decide_stop(&runs, session_id, run_id, owner).map_err(run_error)?;
    let result = result_of(&view.state, view.state.questions_used);
    let result_bytes = serde_json::to_vec(&result).map_err(|_| AiSessionCommandError::Storage)?;
    let recorded = events
        .into_iter()
        .map(|event| {
            record(
                DomainEvent::AiSession(AiSessionEvent::AutomaticRun(event)),
                principal,
                session_id,
                ids,
                clock,
                command_id,
            )
        })
        .collect();
    let receipt = commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: session_id,
                    version: view.version,
                },
                ExpectedStreamVersion {
                    stream_id: view.state.topic_id,
                    version: auth.topic_snapshot.facts.version,
                },
            ],
            events: recorded,
            content_writes: vec![],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest,
                result_bytes,
            },
        })
        .await
        .map_err(map_commit)?;
    decode_result(
        receipt.result_bytes,
        receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
    )
}

/// Whether an earlier output is left out of every later prompt: stale, or
/// resting on a connector material (its text is never sent again).
fn history_withheld(impact: &AiImpact, answer: &ContentRef) -> bool {
    impact.is_stale(answer.content_id) || impact.is_connector_derived(answer.content_id)
}

/// One recorded answer of the run in the order asked, as the next prompt and
/// the duplicate check read it.
struct Earlier {
    question_ref: ContentRef,
    answer_ref: ContentRef,
    question: String,
    answer: String,
}

/// The answered questions of `run` whose generated output is still current
/// for the viewer and whose text is readable, in the order asked.
fn earlier_answers(
    view: &AiSessionView,
    run: &AutomaticRunState,
    impact: &AiImpact,
) -> Vec<Earlier> {
    let Some(shown) = view
        .automatic_runs
        .iter()
        .find(|candidate| candidate.state.run_id == run.run_id)
    else {
        return Vec::new();
    };
    run.questions
        .iter()
        .zip(&shown.questions)
        .filter_map(|(state, shown)| {
            let Some(AutomaticAnswer::Recorded(answer_ref)) = &state.answer else {
                return None;
            };
            let (Some(question), Some(answer)) = (&shown.question, &shown.answer) else {
                return None;
            };
            let output = view
                .automatic_question_outputs
                .iter()
                .find(|output| output.question_ref == state.question)?;
            if history_withheld(impact, &output.answer_ref) {
                return None;
            }
            Some(Earlier {
                question_ref: state.question.clone(),
                answer_ref: answer_ref.clone(),
                question: question.clone(),
                answer: answer.clone(),
            })
        })
        .collect()
}

/// The answered question the steps of a run work on: the run's last question,
/// or the one it took over from the exhausted run before it.
struct Subject {
    question_id: Uuid,
    question_ref: ContentRef,
    answer_ref: ContentRef,
    question: String,
    answer: String,
    steps: Vec<CheckStep>,
}

fn content_key(reference: &ContentRef) -> (Uuid, u64) {
    (reference.content_id, reference.version)
}

/// A question of any run of the session, with its shown texts.
fn find_question(
    view: &AiSessionView,
    question_id: Uuid,
) -> Option<(&AutomaticQuestionState, &crate::AutomaticQuestionView)> {
    view.automatic_runs.iter().find_map(|run| {
        run.state
            .questions
            .iter()
            .zip(&run.questions)
            .find(|(state, _)| state.question_id == question_id)
    })
}

/// The answered question the run's steps work on, with readable texts.
fn subject_of(view: &AiSessionView, run: &AutomaticRunState) -> Option<Subject> {
    let (question_id, question_ref, answer_ref, steps) = match run.questions.last() {
        Some(last) => {
            let Some(AutomaticAnswer::Recorded(answer)) = &last.answer else {
                return None;
            };
            (
                last.question_id,
                last.question.clone(),
                answer.clone(),
                last.steps.clone(),
            )
        }
        None => {
            let carried = run.continued.as_ref()?;
            (
                carried.question_id,
                carried.question.clone(),
                carried.answer.clone(),
                carried.steps.clone(),
            )
        }
    };
    let (_, shown) = find_question(view, question_id)?;
    Some(Subject {
        question_id,
        question_ref,
        answer_ref,
        question: shown.question.clone()?,
        answer: shown.answer.clone()?,
        steps,
    })
}

/// The history outputs whose text actually reached the prompt: an output with
/// no listed reference is a fixed input and always present, any other only when
/// one of its references is in `used`. An exchange the budget left out is no
/// input and must not bind the call to its materials.
fn present_history(history: &[(Uuid, Vec<ContentRef>)], used: &[ContentRef]) -> Vec<Uuid> {
    history
        .iter()
        .filter(|(_, refs)| {
            refs.is_empty() || refs.iter().any(|reference| used.contains(reference))
        })
        .map(|(output, _)| *output)
        .collect()
}

fn question_output<'v>(
    view: &'v AiSessionView,
    question_ref: &ContentRef,
) -> Option<&'v crate::SessionTurn> {
    view.automatic_question_outputs
        .iter()
        .find(|output| output.question_ref == *question_ref)
}

fn step_output<'v>(
    view: &'v AiSessionView,
    question_ref: &ContentRef,
    purpose: &str,
) -> Option<&'v crate::SessionTurn> {
    view.automatic_step_outputs.iter().rev().find(|turn| {
        turn.question_ref == *question_ref
            && turn
                .provenance
                .as_ref()
                .is_some_and(|provenance| provenance.purpose == purpose)
    })
}

fn stored_review(view: &AiSessionView, question_ref: &ContentRef) -> Option<AutomaticAnswerReview> {
    let turn = step_output(view, question_ref, AUTOMATIC_ANSWER_REVIEW_PURPOSE)?;
    serde_json::from_str(&turn.answer).ok()
}

fn stored_check(view: &AiSessionView, question_ref: &ContentRef) -> Option<AutomaticContextCheck> {
    let turn = step_output(view, question_ref, AUTOMATIC_CONTEXT_CHECK_PURPOSE)?;
    serde_json::from_str(&turn.answer).ok()
}

/// Whether the question's generated output is still current for the owner:
/// not stale under `AiImpact` and not resting on a lost source.
fn question_current(
    view: &AiSessionView,
    impact: &AiImpact,
    revoked: &BTreeSet<(Uuid, u64)>,
    question_ref: &ContentRef,
) -> bool {
    question_output(view, question_ref)
        .is_some_and(|output| !history_withheld(impact, &output.answer_ref))
        && !revoked.contains(&content_key(question_ref))
}

/// The first step of the fixed list the question has not finished: the
/// review, then the scope check only when the review left something open,
/// then the next question.
fn next_step(steps: &[CheckStep], review_open: bool) -> CheckStep {
    if !steps.contains(&CheckStep::AnswerReview) {
        CheckStep::AnswerReview
    } else if review_open && !steps.contains(&CheckStep::ContextCheck) {
        CheckStep::ContextCheck
    } else {
        CheckStep::NextQuestion
    }
}

/// The subject and the next step of a run that exists. A run with no question
/// at all is a first start: it asks the next question.
fn plan_of(
    view: &AiSessionView,
    run: &AutomaticRunState,
) -> Result<(Option<Subject>, CheckStep), AiSessionCommandError> {
    if run.questions.is_empty() && run.continued.is_none() {
        return Ok((None, CheckStep::NextQuestion));
    }
    let subject = subject_of(view, run).ok_or(AiSessionCommandError::Conflict)?;
    let open =
        stored_review(view, &subject.question_ref).is_some_and(|review| !review.open.is_empty());
    let step = next_step(&subject.steps, open);
    Ok((Some(subject), step))
}

/// The exhausted run a new explicit start continues, with its target: the
/// session's latest exhausted run, when it holds a target nobody took over yet,
/// the target question's recorded answer is readable and current and, for a
/// scope check, its review output is readable.
fn continuation_of(
    view: &AiSessionView,
    impact: &AiImpact,
    revoked: &BTreeSet<(Uuid, u64)>,
) -> Option<(Uuid, CheckTarget)> {
    let previous = view
        .automatic_runs
        .iter()
        .rev()
        .find(|run| run.state.status == AutomaticRunStatus::Exhausted)?;
    let target = previous.state.next_check?;
    let taken = view.automatic_runs.iter().any(|run| {
        run.state
            .continued
            .as_ref()
            .is_some_and(|carried| carried.previous_run_id == previous.state.run_id)
    });
    if taken {
        return None;
    }
    let (state, shown) = find_question(view, target.question_id)?;
    let Some(AutomaticAnswer::Recorded(_)) = &state.answer else {
        return None;
    };
    shown.question.as_ref()?;
    shown.answer.as_ref()?;
    if !question_current(view, impact, revoked, &state.question) {
        return None;
    }
    if target.step == CheckStep::ContextCheck && stored_review(view, &state.question).is_none() {
        return None;
    }
    Some((previous.state.run_id, target))
}

/// The exchange a run took over from the exhausted run before it, when its
/// texts are readable and its output is still current.
fn carried_exchange(
    view: &AiSessionView,
    run: &AutomaticRunState,
    impact: &AiImpact,
) -> Option<Earlier> {
    let carried = run.continued.as_ref()?;
    let (_, shown) = find_question(view, carried.question_id)?;
    let (question, answer) = (shown.question.clone()?, shown.answer.clone()?);
    let output = question_output(view, &carried.question)?;
    if history_withheld(impact, &output.answer_ref) {
        return None;
    }
    Some(Earlier {
        question_ref: carried.question.clone(),
        answer_ref: carried.answer.clone(),
        question,
        answer,
    })
}

/// The exchanges the next question's prompt carries: the carried one first,
/// then the run's own answered questions in the order asked.
fn run_exchanges(view: &AiSessionView, run: &AutomaticRunState, impact: &AiImpact) -> Vec<Earlier> {
    let mut exchanges: Vec<Earlier> = carried_exchange(view, run, impact).into_iter().collect();
    exchanges.extend(earlier_answers(view, run, impact));
    exchanges
}

/// The review and scope-check notes of the subject question, as the next
/// question's prompt reads them, each with the stored output it renders; only
/// outputs that are still current.
fn step_notes(
    view: &AiSessionView,
    impact: &AiImpact,
    revoked: &BTreeSet<(Uuid, u64)>,
    subject: &Subject,
) -> Vec<(ContentRef, &'static str, String)> {
    let mut notes = Vec::new();
    if revoked.contains(&content_key(&subject.question_ref)) {
        return notes;
    }
    let current = |purpose: &str| {
        step_output(view, &subject.question_ref, purpose)
            .filter(|turn| !history_withheld(impact, &turn.answer_ref))
            .map(|turn| turn.answer_ref.clone())
    };
    if let Some(reference) = current(AUTOMATIC_ANSWER_REVIEW_PURPOSE) {
        if let Some(review) = stored_review(view, &subject.question_ref) {
            notes.push((
                reference,
                "Answer review",
                format!(
                    "Settled: {}\nStill open: {}",
                    review.settled.join("; "),
                    review.open.join("; ")
                ),
            ));
        }
    }
    if let Some(reference) = current(AUTOMATIC_CONTEXT_CHECK_PURPOSE) {
        if let Some(check) = stored_check(view, &subject.question_ref) {
            let findings = if check.findings.is_empty() {
                "none".to_owned()
            } else {
                check.findings.join("; ")
            };
            notes.push((reference, "Context check", format!("Findings: {findings}")));
        }
    }
    notes
}

fn clean_items(items: &[String]) -> Vec<String> {
    items
        .iter()
        .filter_map(|item| clean_text(item, MAX_ITEM_CHARS))
        .take(MAX_ITEMS)
        .collect()
}

/// The stored review: cleaned items, at least one of them.
fn clean_review(review: &AutomaticAnswerReview) -> Option<AutomaticAnswerReview> {
    let settled = clean_items(&review.settled);
    let open = clean_items(&review.open);
    (!settled.is_empty() || !open.is_empty()).then_some(AutomaticAnswerReview { settled, open })
}

/// The stored scope check: cleaned findings. No findings is a valid check:
/// the provided records support none of the open items.
fn clean_check(check: &AutomaticContextCheck) -> AutomaticContextCheck {
    AutomaticContextCheck {
        findings: clean_items(&check.findings),
    }
}

/// What one step of the pipeline leaves behind: a recorded review or scope
/// check (more steps follow), or the end of the command.
enum Stepped {
    Recorded(Uuid),
    Finished(Box<AiSessionResult>),
}

struct StepContext<'a> {
    session_id: Uuid,
    command_id: Uuid,
    model_id: &'a str,
    input_budget: u32,
    answer_language: AnswerLanguage,
    key: &'a IdempotencyKey,
    call_key: &'a IdempotencyKey,
    digest: [u8; 32],
    run_id: Option<Uuid>,
    auth: Authorized,
}

/// The steps of one root command (start or answer) in their fixed order, each
/// with its own admission, under the rule for a run that continues: when a
/// call is refused for good before admission, nothing is in flight and the
/// owner's client drops the command, so the run ends as interrupted (the
/// recorded answer and the recorded steps stay) instead of saying that it
/// prepares a question. A budget refusal is not such a refusal: it records
/// the skipped step as the run's next check and ends the run exhausted.
async fn generate(
    ports: &AutomaticQuestionPorts<'_>,
    principal: &Principal,
    owner: Uuid,
    generation: Generation<'_>,
    progress: &dyn JobProgress,
) -> Result<AiSessionResult, AiSessionCommandError> {
    let (session_id, command_id) = (generation.session_id, generation.command_id);
    let mut live = match generation.kind {
        RunKind::Continue(run_id) => Some(run_id),
        RunKind::Start => None,
    };
    let outcome = generate_step(ports, principal, owner, generation, progress, &mut live).await;
    if let (Some(run_id), Err(error)) = (live, &outcome) {
        if settles_run(error) {
            interrupt_run(
                &ports.model,
                principal,
                owner,
                session_id,
                run_id,
                command_id,
            )
            .await;
        }
    }
    outcome
}

/// Whether a refusal before admission settles the request for good: the
/// owner's client forgets such a command, so nothing would continue the run.
fn settles_run(error: &AiSessionCommandError) -> bool {
    matches!(
        error,
        AiSessionCommandError::NotFound
            | AiSessionCommandError::Unauthenticated
            | AiSessionCommandError::Denied
            | AiSessionCommandError::BudgetExhausted
            | AiSessionCommandError::Conflict
            | AiSessionCommandError::Invalid(_)
    )
}

/// Runs the steps of the command one after the other until the next question
/// is recorded or the run ends. `live` holds the run once it exists.
async fn generate_step(
    ports: &AutomaticQuestionPorts<'_>,
    principal: &Principal,
    owner: Uuid,
    generation: Generation<'_>,
    progress: &dyn JobProgress,
    live: &mut Option<Uuid>,
) -> Result<AiSessionResult, AiSessionCommandError> {
    let Generation {
        session_id,
        command_id,
        model_id,
        input_budget,
        answer_language,
        key,
        call_key,
        digest: request_digest,
        kind,
        auth,
    } = generation;
    let mut run_id = match kind {
        RunKind::Start => None,
        RunKind::Continue(run_id) => Some(run_id),
    };
    let mut first_auth = Some(auth);
    loop {
        let auth = match first_auth.take() {
            Some(auth) => auth,
            None => authorize(ports.model.reader, owner, session_id).await?,
        };
        let stepped = run_step(
            ports,
            principal,
            owner,
            StepContext {
                session_id,
                command_id,
                model_id,
                input_budget,
                answer_language,
                key: &key,
                call_key: &call_key,
                digest: request_digest,
                run_id,
                auth,
            },
            progress,
            live,
        )
        .await?;
        match stepped {
            Stepped::Recorded(id) => run_id = Some(id),
            Stepped::Finished(result) => return Ok(*result),
        }
    }
}

/// Ends a run whose next step the budget refused (free): the skipped step is
/// recorded as the run's next check and the run ends exhausted, in one
/// commit under the root command's receipt. Nothing is charged and the
/// recorded answer and earlier steps stay.
#[allow(clippy::too_many_arguments)]
async fn end_exhausted(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    owner: Uuid,
    view: &AiSessionView,
    topic_version: u64,
    run_id: Uuid,
    question_id: Uuid,
    step: CheckStep,
    key: &IdempotencyKey,
    request_digest: [u8; 32],
    command_id: Uuid,
) -> Result<Stepped, AiSessionCommandError> {
    let session_id = view.state.session_id;
    let runs = runs_state(view);
    let run = runs
        .run(run_id)
        .filter(|run| run.owner_id == owner)
        .ok_or(AiSessionCommandError::NotFound)?;
    if run.status != AutomaticRunStatus::Generating {
        return Err(AiSessionCommandError::Conflict);
    }
    let mut events = decide_record_check_target(
        &runs,
        session_id,
        run_id,
        owner,
        run.topic_version,
        question_id,
        step,
    )
    .map_err(run_error)?;
    let mut after = runs.clone();
    for event in &events {
        after.apply(event).map_err(run_error)?;
    }
    events.extend(
        decide_end(
            &after,
            session_id,
            run_id,
            owner,
            AutomaticRunEnd::Exhausted,
        )
        .map_err(run_error)?,
    );
    let result = result_of(&view.state, view.state.questions_used);
    let result_bytes = serde_json::to_vec(&result).map_err(|_| AiSessionCommandError::Storage)?;
    let recorded = events
        .into_iter()
        .map(|event| {
            record(
                DomainEvent::AiSession(AiSessionEvent::AutomaticRun(event)),
                principal,
                session_id,
                ports.ids,
                ports.clock,
                command_id,
            )
        })
        .collect();
    let receipt = ports
        .commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: session_id,
                    version: view.version,
                },
                ExpectedStreamVersion {
                    stream_id: view.state.topic_id,
                    version: topic_version,
                },
            ],
            events: recorded,
            content_writes: vec![],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: key.clone(),
                request_digest,
                result_bytes,
            },
        })
        .await
        .map_err(map_commit)?;
    Ok(Stepped::Finished(Box::new(decode_result(
        receipt.result_bytes,
        receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
    )?)))
}

/// The refusal of a step for the budget before any admission: a run that
/// exists and has a subject ends exhausted at that step; otherwise (a first
/// start has no run yet) the refusal is the plain free one.
#[allow(clippy::too_many_arguments)]
async fn budget_refused(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    owner: Uuid,
    view: &AiSessionView,
    topic_version: u64,
    run_id: Option<Uuid>,
    plan: Option<&(Option<Subject>, CheckStep)>,
    key: &IdempotencyKey,
    request_digest: [u8; 32],
    command_id: Uuid,
) -> Result<Stepped, AiSessionCommandError> {
    match (run_id, plan) {
        (Some(run_id), Some((Some(subject), step))) => {
            end_exhausted(
                ports,
                principal,
                owner,
                view,
                topic_version,
                run_id,
                subject.question_id,
                *step,
                key,
                request_digest,
                command_id,
            )
            .await
        }
        _ => Err(AiSessionCommandError::BudgetExhausted),
    }
}

/// One step: its own admission and provider call and the recording of its
/// output. All pre-admission refusals are uncharged; every error after a
/// positive admission is a charged variant and closes a still-generating run.
async fn run_step(
    ports: &AutomaticQuestionPorts<'_>,
    principal: &Principal,
    owner: Uuid,
    context: StepContext<'_>,
    progress: &dyn JobProgress,
    live: &mut Option<Uuid>,
) -> Result<Stepped, AiSessionCommandError> {
    let model_ports = &ports.model;
    let AiSessionModelPorts {
        commit,
        reader,
        workbench,
        content,
        ids,
        clock,
        ..
    } = *model_ports;
    let StepContext {
        session_id,
        command_id,
        model_id,
        input_budget,
        answer_language,
        key,
        call_key: root_call_key,
        digest: request_digest,
        run_id: existing_run,
        auth,
    } = context;
    let Authorized {
        topic_snapshot,
        access: topic_access,
    } = auth;
    let view = reader
        .session_content(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if view.state.owner_id != owner {
        return Err(AiSessionCommandError::NotFound);
    }
    let topic_id = view.state.topic_id;
    let runs = runs_state(&view);
    // A run that exists plans its step from the view alone.
    let mut planned: Option<(Option<Subject>, CheckStep)> = None;
    if let Some(run_id) = existing_run {
        let run = runs
            .run(run_id)
            .filter(|run| run.owner_id == owner)
            .ok_or(AiSessionCommandError::NotFound)?;
        if run.status != AutomaticRunStatus::Generating {
            return Err(AiSessionCommandError::Conflict);
        }
        if run.topic_version != topic_snapshot.facts.version {
            interrupt_run(
                model_ports,
                principal,
                owner,
                session_id,
                run_id,
                command_id,
            )
            .await;
            return Err(AiSessionCommandError::Conflict);
        }
        planned = Some(plan_of(&view, run)?);
    }
    if budget_block(&view.state) == Some(BudgetBlock::QuestionLimit) {
        return budget_refused(
            model_ports,
            principal,
            owner,
            &view,
            topic_snapshot.facts.version,
            existing_run,
            planned.as_ref(),
            key,
            request_digest,
            command_id,
        )
        .await;
    }
    let (approval, approval_position): (DataProcessingApprovalSet, crate::LedgerPosition) = reader
        .current_data_processing(topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Denied)?;
    if !approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, topic_id) {
        return Err(AiSessionCommandError::Denied);
    }
    if budget_block(&view.state) == Some(BudgetBlock::SessionPaused) {
        return budget_refused(
            model_ports,
            principal,
            owner,
            &view,
            topic_snapshot.facts.version,
            existing_run,
            planned.as_ref(),
            key,
            request_digest,
            command_id,
        )
        .await;
    }
    let topic = reader
        .topic_content(topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let s1 = workbench
        .workbench_snapshot(topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if s1.access.facts.version != topic_snapshot.facts.version {
        return Err(AiSessionCommandError::Conflict);
    }
    let fold = Fold::from_snapshot(&s1);
    let impact = AiImpact::evaluate(owner, &s1, &view);
    let revoked = revoked_questions(&view, &impact);
    let (run_id, run_now, before_admission, (subject, step)) = match existing_run {
        Some(run_id) => {
            let run = runs
                .run(run_id)
                .ok_or(AiSessionCommandError::NotFound)?
                .clone();
            let plan = planned.take().ok_or(AiSessionCommandError::Storage)?;
            (run_id, run, Vec::new(), plan)
        }
        None => {
            let run_id = ids.next_uuid();
            let mut events = decide_start(
                &runs,
                session_id,
                run_id,
                owner,
                topic_id,
                topic_snapshot.facts.version,
            )
            .map_err(run_error)?;
            let mut prospective = runs.clone();
            for event in &events {
                prospective.apply(event).map_err(run_error)?;
            }
            // A new explicit start takes over the exhausted run's target when
            // it is still valid; the takeover joins the first admission.
            if let Some((previous, target)) = continuation_of(&view, &impact, &revoked) {
                let carried = decide_continue(
                    &prospective,
                    session_id,
                    run_id,
                    owner,
                    previous,
                    target.question_id,
                    target.step,
                )
                .map_err(run_error)?;
                for event in &carried {
                    prospective.apply(event).map_err(run_error)?;
                }
                events.extend(carried);
            }
            let run = prospective
                .run(run_id)
                .ok_or(AiSessionCommandError::Storage)?
                .clone();
            let plan = plan_of(&view, &run)?;
            (
                run_id,
                run,
                events
                    .into_iter()
                    .map(AiSessionEvent::AutomaticRun)
                    .collect::<Vec<_>>(),
                plan,
            )
        }
    };
    if step != CheckStep::NextQuestion {
        let current = subject.as_ref().is_some_and(|subject| {
            question_current(&view, &impact, &revoked, &subject.question_ref)
        });
        if !current {
            return Err(AiSessionCommandError::Conflict);
        }
    }
    let review = if step == CheckStep::ContextCheck {
        let subject = subject.as_ref().ok_or(AiSessionCommandError::Conflict)?;
        // A review rests only on the references its question rested on, so
        // `question_current` above already withholds a connector-derived one.
        Some((
            step_output(
                &view,
                &subject.question_ref,
                AUTOMATIC_ANSWER_REVIEW_PURPOSE,
            )
            .ok_or(AiSessionCommandError::Conflict)?,
            stored_review(&view, &subject.question_ref).ok_or(AiSessionCommandError::Conflict)?,
        ))
    } else {
        None
    };
    progress
        .entered(step_job(step), ProgressStageWire::ContextAssembly)
        .await;
    let earlier = run_exchanges(&view, &run_now, &impact);
    // The question carried from the ended run counts: the next question of a
    // continued run is not the first one the member was asked.
    let question_number =
        u32::try_from(run_now.questions.len() + usize::from(run_now.continued.is_some()) + 1)
            .map_err(|_| AiSessionCommandError::Storage)?;
    let note_texts = match (step, &subject) {
        (CheckStep::NextQuestion, Some(subject)) => step_notes(&view, &impact, &revoked, subject),
        _ => Vec::new(),
    };
    // Each history output with the references whose presence in the prompt
    // makes it an input; an empty list is a fixed input, always present.
    let history_outputs: Vec<(Uuid, Vec<ContentRef>)> = match (step, &subject) {
        (CheckStep::NextQuestion, _) | (_, None) => view
            .automatic_question_outputs
            .iter()
            .filter(|output| {
                earlier
                    .iter()
                    .any(|e| e.question_ref == output.question_ref)
            })
            .map(|output| {
                (
                    output.answer_ref.content_id,
                    vec![output.question_ref.clone(), output.answer_ref.clone()],
                )
            })
            .chain(
                note_texts
                    .iter()
                    .map(|(reference, _, _)| (reference.content_id, vec![reference.clone()])),
            )
            .collect(),
        (_, Some(subject)) => question_output(&view, &subject.question_ref)
            .map(|output| output.answer_ref.content_id)
            .into_iter()
            .chain(review.as_ref().map(|(turn, _)| turn.answer_ref.content_id))
            .map(|output| (output, Vec::new()))
            .collect(),
    };
    // Existing evidence only a question prompt may offer: the readable
    // materials and the owner's own current check. The streams of the ones
    // that went into the request are guarded once it is assembled.
    let mut offered: Vec<EvidenceOffer> = if step == CheckStep::NextQuestion {
        existing_evidence::offers(owner, &s1, &fold)
    } else {
        Vec::new()
    };
    let carried = ContextAssembler::perspectives_unrequested(&s1, owner, &fold);
    let withheld = carried.markers();
    let perspective_records = carried.records;
    let mut pool = Vec::with_capacity(2 + earlier.len() * 2);
    for reference in [&topic.title, &topic.purpose] {
        pool.push(crate::EvidenceCandidate {
            reference: reference.clone(),
            topic_id,
            private_owner: None,
            shared_recipients: Default::default(),
            event_id: None,
        });
    }
    for exchange in &earlier {
        for reference in [&exchange.question_ref, &exchange.answer_ref] {
            pool.push(crate::EvidenceCandidate {
                reference: reference.clone(),
                topic_id,
                private_owner: Some(owner),
                shared_recipients: Default::default(),
                event_id: None,
            });
        }
    }
    for (reference, _, _) in &note_texts {
        pool.push(crate::EvidenceCandidate {
            reference: reference.clone(),
            topic_id,
            private_owner: Some(owner),
            shared_recipients: Default::default(),
            event_id: None,
        });
    }
    for record in &perspective_records {
        pool.extend(record.candidates.iter().cloned());
    }
    // A review or scope check rests on the question and the owner's answer
    // (and the review output), plus the references the question itself rested
    // on, each only while the access service still allows it.
    let candidates = match (step, &subject) {
        (CheckStep::NextQuestion, _) | (_, None) => pool,
        (_, Some(subject)) => {
            let rested = question_output(&view, &subject.question_ref)
                .and_then(|output| output.provenance.as_ref())
                .map(|provenance| provenance.used_content.clone())
                .unwrap_or_default();
            let owned = |reference: &ContentRef| crate::EvidenceCandidate {
                reference: reference.clone(),
                topic_id,
                private_owner: Some(owner),
                shared_recipients: Default::default(),
                event_id: None,
            };
            let mut list = vec![owned(&subject.question_ref), owned(&subject.answer_ref)];
            if let Some((turn, _)) = &review {
                list.push(owned(&turn.answer_ref));
            }
            for candidate in pool {
                if rested.contains(&candidate.reference)
                    && !list
                        .iter()
                        .any(|listed| listed.reference == candidate.reference)
                {
                    list.push(candidate);
                }
            }
            list
        }
    };
    let step_fixed: Vec<ContentRef> = candidates
        .iter()
        .map(|candidate| candidate.reference.clone())
        .collect();
    let evidence = AccessService::<dyn AccessReadPort>::filter_evidence_snapshot(
        owner,
        candidates,
        std::slice::from_ref(&topic_snapshot),
    );
    let allowed = |reference: &ContentRef| {
        evidence
            .allowed
            .iter()
            .any(|candidate| candidate.reference == *reference)
    };
    let title = if allowed(&topic.title) {
        Some(
            content
                .get(&topic.title)
                .await
                .map_err(map_commit)?
                .ok_or(AiSessionCommandError::Storage)?,
        )
    } else {
        None
    };
    let purpose = if allowed(&topic.purpose) {
        Some(
            content
                .get(&topic.purpose)
                .await
                .map_err(map_commit)?
                .ok_or(AiSessionCommandError::Storage)?,
        )
    } else {
        None
    };
    let mut perspectives = Vec::new();
    for record in perspective_records {
        if !record
            .candidates
            .iter()
            .all(|candidate| evidence.allowed.contains(candidate))
        {
            continue;
        }
        let mut bodies = Vec::with_capacity(record.candidates.len());
        for candidate in &record.candidates {
            if !approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, candidate.topic_id) {
                return Err(AiSessionCommandError::Denied);
            }
            bodies.push(
                content
                    .get(&candidate.reference)
                    .await
                    .map_err(map_commit)?
                    .ok_or(AiSessionCommandError::Storage)?,
            );
        }
        perspectives.push((record, bodies));
    }
    let mut offer_texts = Vec::with_capacity(offered.len());
    let mut loaded = Vec::with_capacity(offered.len());
    for offer in std::mem::take(&mut offered) {
        let mut bodies = Vec::with_capacity(offer.refs.len());
        for reference in &offer.refs {
            match content.get(reference).await.map_err(map_commit)? {
                Some(body) => bodies.push(body),
                None => break,
            }
        }
        // An offer whose text cannot be read is simply not offered.
        if bodies.len() == offer.refs.len() {
            offer_texts.push(existing_evidence::render(&offer, &bodies));
            loaded.push(offer);
        }
    }
    offered = loaded;
    let mut context = match step {
        CheckStep::NextQuestion => {
            let offers: Vec<AutomaticOffer<'_>> = offered
                .iter()
                .zip(&offer_texts)
                .map(|(offer, text)| AutomaticOffer {
                    handle: &offer.handle,
                    label: offer.label,
                    text,
                    refs: &offer.refs,
                    event_id: offer.event_id,
                })
                .collect();
            let exchanges: Vec<AutomaticExchange<'_>> = earlier
                .iter()
                .map(|exchange| AutomaticExchange {
                    question_ref: exchange.question_ref.clone(),
                    answer_ref: exchange.answer_ref.clone(),
                    question: &exchange.question,
                    answer: &exchange.answer,
                })
                .collect();
            let notes: Vec<AutomaticNote<'_>> = note_texts
                .iter()
                .map(|(reference, label, text)| AutomaticNote {
                    reference: reference.clone(),
                    label,
                    text: text.as_str(),
                })
                .collect();
            ContextAssembler::automatic_question(AutomaticQuestionInput {
                title: title.as_deref().unwrap_or_default(),
                purpose: purpose.as_deref().unwrap_or_default(),
                evidence,
                fixed: &[topic.title.clone(), topic.purpose.clone()],
                perspectives,
                withheld,
                step: question_number,
                exchanges: &exchanges,
                notes: &notes,
                offers: &offers,
                input_budget,
                approval: &approval,
                model_id,
            })?
        }
        CheckStep::AnswerReview => {
            let subject = subject.as_ref().ok_or(AiSessionCommandError::Conflict)?;
            ContextAssembler::automatic_answer_review(AutomaticAnswerReviewInput {
                question: &subject.question,
                answer: &subject.answer,
                topic: title.as_deref().zip(purpose.as_deref()),
                perspectives,
                withheld,
                evidence,
                fixed: &step_fixed,
                input_budget,
                approval: &approval,
                model_id,
            })?
        }
        CheckStep::ContextCheck => {
            let subject = subject.as_ref().ok_or(AiSessionCommandError::Conflict)?;
            let (_, stored) = review.as_ref().ok_or(AiSessionCommandError::Conflict)?;
            ContextAssembler::automatic_context_check(AutomaticContextCheckInput {
                open: &stored.open,
                question: &subject.question,
                answer: &subject.answer,
                settled: &stored.settled,
                topic: title.as_deref().zip(purpose.as_deref()),
                perspectives,
                withheld,
                evidence,
                fixed: &step_fixed,
                input_budget,
                approval: &approval,
                model_id,
            })?
        }
    };
    // Only what actually reached the provider was offered.
    offered.retain(|offer| {
        offer
            .refs
            .first()
            .is_some_and(|primary| context.used_content.contains(primary))
    });
    // Only history that reached the prompt was an input: an exchange the
    // budget left out is not guarded.
    let present = present_history(&history_outputs, &context.used_content);
    let mut history_materials = impact.material_dependencies_for(&present);
    // An offered material left out of the prompt (too large for what the
    // budget left) is no input: its stream is not guarded.
    for offer in &offered {
        if let CoveringEvidence::Material { material_id, .. } = offer.evidence {
            history_materials.push(material_id);
        }
    }
    let context_versions =
        ContextAssembler::context_stream_versions_with_fold(&s1, &fold, owner, &history_materials);
    // Report the model wait before the last checks, never between them and
    // the provider call.
    progress
        .entered(step_job(step), ProgressStageWire::ModelWait)
        .await;
    let refreshed_topic = reader
        .topic_access_snapshot(topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Conflict)?;
    if refreshed_topic.facts.version != topic_snapshot.facts.version
        || !AccessService::<dyn AccessReadPort>::session_decision(
            owner,
            &refreshed_topic,
            view.state.owner_id,
        )
        .allowed
    {
        return Err(AiSessionCommandError::Conflict);
    }
    let before_model = workbench
        .workbench_snapshot(topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Conflict)?;
    let before_fold = Fold::from_snapshot(&before_model);
    if ContextAssembler::context_stream_versions_with_fold(
        &before_model,
        &before_fold,
        owner,
        &history_materials,
    ) != context_versions
    {
        return Err(AiSessionCommandError::Conflict);
    }
    let (refreshed_approval, refreshed_approval_position) = reader
        .current_data_processing(topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Denied)?;
    if !refreshed_approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, topic_id) {
        return Err(AiSessionCommandError::Denied);
    }
    let approval_position = approval_position.max(refreshed_approval_position);
    let expected_versions = |versions: &std::collections::BTreeMap<Uuid, u64>| {
        versions
            .iter()
            .map(|(stream_id, version)| ExpectedStreamVersion {
                stream_id: *stream_id,
                version: *version,
            })
            .collect::<Vec<_>>()
    };
    let call_key = step_call_key(root_call_key, step);
    let admitted = call_model(
        model_ports,
        principal,
        ModelCallSlot {
            key: &call_key,
            request_digest,
            state: &view.state,
            session_version: view.version,
            kind: step_kind(step),
            run_id: Some(run_id),
            guard: TopicSnapshotGuard::approval_only(
                topic_id,
                MODEL_PROVIDER,
                MODEL_PURPOSE,
                approval_position,
            ),
            expected_versions: expected_versions(&context_versions),
            before_admission,
        },
        ModelRequest {
            model_id: model_id.to_owned(),
            instructions: super::context_assembler::with_answer_language(
                std::mem::take(&mut context.instructions),
                answer_language,
            ),
            data: std::mem::take(&mut context.data),
            purpose: step_purpose(step).to_owned(),
            topic_id,
        },
    )
    .await;
    let (admission, answer) = match admitted {
        Ok(admitted) => admitted,
        Err(error) => {
            if is_charged(&error) {
                interrupt_run(
                    model_ports,
                    principal,
                    owner,
                    session_id,
                    run_id,
                    command_id,
                )
                .await;
            } else if matches!(
                error,
                AiSessionCommandError::BudgetExhausted | AiSessionCommandError::Conflict
            ) && existing_run.is_some()
            {
                // The slot went to another command first: the refusal is
                // free, and the skipped step becomes the run's next check. A
                // lost session version names no cause, so a conflict counts
                // only when a fresh read shows the question limit reached.
                if let Some(subject) = &subject {
                    let fresh = match reader.session_content(session_id).await {
                        Ok(Some(fresh)) => fresh,
                        // A failed re-read leaves a conflict a conflict.
                        _ if error == AiSessionCommandError::Conflict => return Err(error),
                        Ok(None) => return Err(AiSessionCommandError::NotFound),
                        Err(read) => return Err(map_commit(read)),
                    };
                    if error == AiSessionCommandError::BudgetExhausted
                        || budget_block(&fresh.state) == Some(BudgetBlock::QuestionLimit)
                    {
                        return end_exhausted(
                            model_ports,
                            principal,
                            owner,
                            &fresh,
                            topic_snapshot.facts.version,
                            run_id,
                            subject.question_id,
                            step,
                            key,
                            request_digest,
                            command_id,
                        )
                        .await;
                    }
                }
            }
            return Err(error);
        }
    };
    *live = Some(run_id);

    // The call is charged: every failure from here on keeps the debit.
    let outcome = async {
        progress
            .entered(step_job(step), ProgressStageWire::Recording)
            .await;
        let s2 = workbench
            .workbench_snapshot(topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Conflict)?;
        let s2_fold = Fold::from_snapshot(&s2);
        if ContextAssembler::context_stream_versions_with_fold(
            &s2,
            &s2_fold,
            owner,
            &history_materials,
        ) != context_versions
            || !AccessService::<dyn AccessReadPort>::session_decision(
                owner,
                &s2.access,
                view.state.owner_id,
            )
            .allowed
        {
            return Err(AiSessionCommandError::Conflict);
        }
        let (commit_approval, commit_approval_position) = reader
            .current_data_processing(topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Denied)?;
        if !commit_approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, topic_id) {
            return Err(AiSessionCommandError::Denied);
        }
        let result_approval_position = approval_position.max(commit_approval_position);
        // The session as the admission left it, and any later change to it.
        let output_view = reader
            .session_content(session_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        let authorization_position =
            i64::try_from(topic_access.authorization_position.max(approval_position))
                .map_err(|_| AiSessionCommandError::Storage)?;
        let build = |question: ContentRef, answer: ContentRef| AskQuestion {
            session_id,
            owner_id: owner,
            question,
            answer,
            used_content: context.used_content.clone(),
            used_event_ids: context.used_event_ids.clone(),
            model_id: model_id.to_owned(),
            assembly_version: step_assembly_version(step).to_owned(),
            authorization_position,
            excluded_count: context.excluded_count,
            excluded_reason: context.excluded_reason.clone(),
            facilitation_mode: None,
        };
        let result = result_of(&output_view.state, output_view.state.questions_used);
        let result_bytes =
            serde_json::to_vec(&result).map_err(|_| AiSessionCommandError::Storage)?;
        let mut versions = expected_versions(&context_versions);
        versions.push(ExpectedStreamVersion {
            stream_id: session_id,
            version: output_view.version,
        });
        let topic_guard = Some(TopicSnapshotGuard::approval_only(
            topic_id,
            MODEL_PROVIDER,
            MODEL_PURPOSE,
            result_approval_position,
        ));
        match step {
            CheckStep::AnswerReview | CheckStep::ContextCheck => {
                let subject = subject.as_ref().ok_or(AiSessionCommandError::Storage)?;
                let body = if step == CheckStep::AnswerReview {
                    let review = answer
                        .automatic_review
                        .as_ref()
                        .and_then(clean_review)
                        .ok_or(AiSessionCommandError::InvalidModelResponse)?;
                    serde_json::to_string(&review)
                } else {
                    let check = answer
                        .automatic_context_check
                        .as_ref()
                        .map(clean_check)
                        .ok_or(AiSessionCommandError::InvalidModelResponse)?;
                    serde_json::to_string(&check)
                }
                .map_err(|_| AiSessionCommandError::Storage)?;
                let output_ref = ContentRef {
                    content_id: ids.next_uuid(),
                    version: 1,
                };
                let command = build(subject.question_ref.clone(), output_ref.clone());
                let mut events: Vec<AiSessionEvent> = if step == CheckStep::AnswerReview {
                    decide_automatic_answer_review_output(&output_view.state, command, &admission)
                } else {
                    decide_automatic_context_check_output(&output_view.state, command, &admission)
                }
                .map_err(|_| AiSessionCommandError::Denied)?;
                let run_state = runs_state(&output_view);
                let run_events = decide_record_step(
                    &run_state,
                    session_id,
                    run_id,
                    owner,
                    s2.access.facts.version,
                    subject.question_id,
                    step,
                    admission.call_id,
                    output_ref.clone(),
                )
                .map_err(run_error)?;
                events.extend(run_events.into_iter().map(AiSessionEvent::AutomaticRun));
                let recorded = events
                    .into_iter()
                    .map(|event| {
                        record(
                            DomainEvent::AiSession(event),
                            principal,
                            session_id,
                            ids,
                            clock,
                            key.key,
                        )
                    })
                    .collect();
                commit
                    .commit(CommitBatch {
                        topic_guard,
                        expected_versions: versions,
                        events: recorded,
                        content_writes: vec![ContentWrite {
                            reference: output_ref,
                            body,
                        }],
                        attachment_writes: vec![],
                        reservation_judged_at_micros: None,
                        idempotency: IdempotencyRecord {
                            key: step_record_key(root_call_key, step),
                            request_digest,
                            result_bytes,
                        },
                    })
                    .await
                    .map_err(map_commit)?;
                Ok(Stepped::Recorded(run_id))
            }
            CheckStep::NextQuestion => {
                let proposal = answer
                    .automatic_question
                    .ok_or(AiSessionCommandError::InvalidModelResponse)?;
                let question = clean_text(&proposal.question, MAX_QUESTION_CHARS)
                    .ok_or(AiSessionCommandError::InvalidModelResponse)?;
                let reason = clean_text(&proposal.reason, MAX_REASON_CHARS)
                    .ok_or(AiSessionCommandError::InvalidModelResponse)?;
                let mut run_state = runs_state(&output_view);
                let output_impact = AiImpact::evaluate(owner, &s2, &output_view);
                // The same question already answered in this run, or carried
                // into it from the exhausted run, is covered by that answer
                // while it is still current; otherwise an exact
                // 4.3 match of the owner's own fresh answer covers it. Judged
                // right before the recording, never before the call.
                let normalized = normalize_question(&question);
                let covered_in_run = run_state.run(run_id).and_then(|run| {
                    run_exchanges(&output_view, run, &output_impact)
                        .into_iter()
                        .find(|earlier| normalize_question(&earlier.question) == normalized)
                        .map(|earlier| earlier.answer_ref)
                });
                let reuse = match covered_in_run {
                    Some(source) => Some(source),
                    None => ReuseCandidates::new(reader, workbench, ports.ledger)
                        .current_automatic_answer_ref(owner, topic_id, &question)
                        .await
                        .map_err(map_commit)?,
                };
                // Otherwise the model may have judged existing, readable and
                // current evidence it was offered sufficient. Judged on the
                // same fresh snapshot, never before the call.
                let covering = if reuse.is_some() {
                    None
                } else {
                    existing_evidence::covering(
                        owner,
                        &s2,
                        &s2_fold,
                        &offered,
                        &proposal.sufficient_evidence,
                    )
                };
                let question_ref = ContentRef {
                    content_id: ids.next_uuid(),
                    version: 1,
                };
                let answer_ref = ContentRef {
                    content_id: ids.next_uuid(),
                    version: 1,
                };
                let question_id = ids.next_uuid();
                let command = build(question_ref.clone(), answer_ref.clone());
                let mut events: Vec<AiSessionEvent> =
                    decide_automatic_question_output(&output_view.state, command, &admission)
                        .map_err(|_| AiSessionCommandError::Denied)?;
                let mut run_events: Vec<AutomaticRunEvent> = decide_propose_question(
                    &run_state,
                    session_id,
                    run_id,
                    owner,
                    s2.access.facts.version,
                    question_id,
                    admission.call_id,
                    question_ref.clone(),
                    answer_ref.clone(),
                )
                .map_err(run_error)?;
                for event in &run_events {
                    run_state.apply(event).map_err(run_error)?;
                }
                if let Some(source) = reuse.clone() {
                    let reused = decide_reuse_answer(
                        &run_state,
                        session_id,
                        run_id,
                        owner,
                        s2.access.facts.version,
                        question_id,
                        source,
                    )
                    .map_err(run_error)?;
                    for event in &reused {
                        run_state.apply(event).map_err(run_error)?;
                    }
                    run_events.extend(reused);
                }
                if let Some(evidence) = covering.clone() {
                    let covered = decide_cover_question(
                        &run_state,
                        session_id,
                        run_id,
                        owner,
                        s2.access.facts.version,
                        question_id,
                        evidence,
                    )
                    .map_err(run_error)?;
                    for event in &covered {
                        run_state.apply(event).map_err(run_error)?;
                    }
                    run_events.extend(covered);
                }
                // The admitted call may have used the last slot; the proposal
                // is then recorded first and the run ends exhausted, its
                // question still open.
                let end = if output_view.state.questions_used >= output_view.state.question_limit {
                    Some(AutomaticRunEnd::Exhausted)
                } else if reuse.is_some() || covering.is_some() {
                    Some(AutomaticRunEnd::Completed)
                } else {
                    None
                };
                if let Some(status) = end {
                    run_events.extend(
                        decide_end(&run_state, session_id, run_id, owner, status)
                            .map_err(run_error)?,
                    );
                }
                events.extend(run_events.into_iter().map(AiSessionEvent::AutomaticRun));
                let recorded = events
                    .into_iter()
                    .map(|event| {
                        record(
                            DomainEvent::AiSession(event),
                            principal,
                            session_id,
                            ids,
                            clock,
                            key.key,
                        )
                    })
                    .collect();
                let receipt = commit
                    .commit(CommitBatch {
                        topic_guard,
                        expected_versions: versions,
                        events: recorded,
                        content_writes: vec![
                            ContentWrite {
                                reference: question_ref,
                                body: question,
                            },
                            ContentWrite {
                                reference: answer_ref,
                                body: reason,
                            },
                        ],
                        attachment_writes: vec![],
                        reservation_judged_at_micros: None,
                        idempotency: IdempotencyRecord {
                            key: key.clone(),
                            request_digest,
                            result_bytes,
                        },
                    })
                    .await
                    .map_err(map_commit)?;
                Ok(Stepped::Finished(Box::new(decode_result(
                    receipt.result_bytes,
                    receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
                )?)))
            }
        }
    }
    .await;
    match outcome {
        Ok(stepped) => Ok(stepped),
        Err(error) => {
            interrupt_run(
                model_ports,
                principal,
                owner,
                session_id,
                run_id,
                command_id,
            )
            .await;
            Err(charged(error))
        }
    }
}

/// Whether the generated output's source was withdrawn or lost: the question
/// keeps no protected text.
fn source_revoked(reasons: &[AiStaleReasonWire]) -> bool {
    reasons.iter().any(|reason| {
        matches!(
            reason,
            AiStaleReasonWire::SourceWithdrawn
                | AiStaleReasonWire::OriginalLocationUnavailable
                | AiStaleReasonWire::SourceDeletionRequested
        )
    })
}

/// The questions (by question content id and version) whose output rests on a
/// withdrawn or lost source, directly or through an earlier question its
/// prompt carried.
fn revoked_questions(view: &AiSessionView, impact: &AiImpact) -> BTreeSet<(Uuid, u64)> {
    let key = |reference: &ContentRef| (reference.content_id, reference.version);
    let mut revoked: BTreeSet<(Uuid, u64)> = view
        .automatic_question_outputs
        .iter()
        .chain(&view.automatic_step_outputs)
        .filter(|output| source_revoked(&impact.stale(output.answer_ref.content_id)))
        .map(|output| key(&output.question_ref))
        .collect();
    loop {
        let before = revoked.len();
        for output in view
            .automatic_question_outputs
            .iter()
            .chain(&view.automatic_step_outputs)
        {
            let inherits = output.provenance.as_ref().is_some_and(|provenance| {
                provenance
                    .used_content
                    .iter()
                    .any(|used| revoked.contains(&key(used)))
            });
            if inherits {
                revoked.insert(key(&output.question_ref));
            }
        }
        if revoked.len() == before {
            return revoked;
        }
    }
}

/// Presents the owner's runs as wire, from the snapshot they already took. Only the
/// session owner with current topic access sees anything; a question whose
/// generated output rests on a withdrawn or lost source keeps no question,
/// reason or answer text. A stale question stays visible as history (it is
/// not answerable as current; see
/// [`answer_automatic_question_with_progress`]). A reused answer is only a
/// flag; the view never carries its body.
pub fn present_automatic_runs(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    view: &AiSessionView,
    impact: &AiImpact,
) -> Vec<AutomaticRunWire> {
    if view.state.owner_id != viewer
        || !AccessService::<dyn AccessReadPort>::session_decision(
            viewer,
            &snapshot.access,
            view.state.owner_id,
        )
        .allowed
    {
        return Vec::new();
    }
    let revoked = revoked_questions(view, impact);
    // Judged again as the owner can read it now: evidence that is withdrawn,
    // revised, unreadable or of an older topic version is no longer shown.
    let fold = view
        .automatic_runs
        .iter()
        .any(|run| run.state.questions.iter().any(|q| q.covered.is_some()))
        .then(|| Fold::from_snapshot(snapshot));
    let covered_by = |covered: &[CoveringEvidence]| -> Vec<CoveredByWire> {
        let Some(fold) = &fold else {
            return Vec::new();
        };
        covered
            .iter()
            .filter(|evidence| existing_evidence::verify(viewer, snapshot, fold, evidence))
            .map(|evidence| match evidence {
                CoveringEvidence::Material {
                    material_id,
                    version,
                } => CoveredByWire::Material {
                    material_id: *material_id,
                    version: *version,
                },
                CoveringEvidence::UnderstandingCheck { topic_version, .. } => {
                    CoveredByWire::UnderstandingCheck {
                        topic_version: *topic_version,
                    }
                }
            })
            .collect()
    };
    let step_wire = |step: CheckStep| match step {
        CheckStep::AnswerReview => CheckStepWire::AnswerReview,
        CheckStep::ContextCheck => CheckStepWire::ContextCheck,
        CheckStep::NextQuestion => CheckStepWire::NextQuestion,
    };
    view.automatic_runs
        .iter()
        .map(|run| AutomaticRunWire {
            run_id: run.state.run_id,
            status: match run.state.status {
                AutomaticRunStatus::Generating => AutomaticRunStatusWire::Generating,
                AutomaticRunStatus::WaitingForAnswer => AutomaticRunStatusWire::WaitingForAnswer,
                AutomaticRunStatus::Exhausted => AutomaticRunStatusWire::Exhausted,
                AutomaticRunStatus::Stopped => AutomaticRunStatusWire::Stopped,
                AutomaticRunStatus::Interrupted => AutomaticRunStatusWire::Interrupted,
                AutomaticRunStatus::Completed => AutomaticRunStatusWire::Completed,
            },
            topic_version: run.state.topic_version,
            next_check: run.state.next_check.map(|target| step_wire(target.step)),
            continued: run
                .state
                .continued
                .as_ref()
                .map(|carried| step_wire(carried.step)),
            questions: run
                .state
                .questions
                .iter()
                .zip(&run.questions)
                .map(|(state, shown)| {
                    let readable =
                        !revoked.contains(&(state.question.content_id, state.question.version));
                    let answerable = readable
                        && shown.question.is_some()
                        && state.answer.is_none()
                        && run.state.topic_version == snapshot.access.facts.version
                        && (matches!(
                            run.state.status,
                            AutomaticRunStatus::WaitingForAnswer | AutomaticRunStatus::Exhausted
                        ) || (run.state.status == AutomaticRunStatus::Completed
                            && state.covered.is_some()))
                        && !impact.is_stale(state.reason.content_id);
                    AutomaticQuestionWire {
                        question_id: shown.question_id,
                        question: if readable {
                            shown.question.clone()
                        } else {
                            None
                        },
                        reason: if readable { shown.reason.clone() } else { None },
                        answer: if readable { shown.answer.clone() } else { None },
                        reused: shown.reused,
                        covered_by: if readable {
                            state.covered.as_deref().map(covered_by).unwrap_or_default()
                        } else {
                            Vec::new()
                        },
                        answerable,
                        steps: state.steps.iter().map(|step| step_wire(*step)).collect(),
                    }
                })
                .collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(n: u128) -> ContentRef {
        ContentRef {
            content_id: Uuid::from_u128(n),
            version: 1,
        }
    }

    #[test]
    fn a_budget_excluded_exchange_is_no_history_input_but_a_fixed_one_always_is() {
        let included = Uuid::from_u128(1);
        let excluded = Uuid::from_u128(2);
        let fixed = Uuid::from_u128(3);
        let history = vec![
            (included, vec![reference(10), reference(11)]),
            (excluded, vec![reference(20), reference(21)]),
            (fixed, Vec::new()),
        ];
        // Only the answer of the first exchange reached the prompt.
        let used = [reference(11), reference(99)];
        assert_eq!(present_history(&history, &used), vec![included, fixed]);
    }
}
