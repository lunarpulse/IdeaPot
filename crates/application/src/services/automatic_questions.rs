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
//! A run's `Started` (and a human answer's events) are committed with, or
//! before, the call's single atomic admission; every error after a positive
//! admission keeps the debit and is a typed charged error. A charged failure
//! closes a still-generating run as interrupted, so only a new explicit start
//! can ask again.

use std::collections::BTreeSet;

use super::access::AccessService;
use super::ai_impact::AiImpact;
use super::ai_session::{
    decode_result, map_commit, principal_id, record, AiSessionCommandError, AiSessionCommandPorts,
    AiSessionModelPorts, AiSessionResult,
};
use super::context_assembler::{
    AutomaticExchange, AutomaticQuestionInput, ContextAssembler,
    AUTOMATIC_QUESTION_ASSEMBLY_VERSION,
};
use super::model_admission::{call_model, charged, ModelCallSlot};
use super::reuse_candidates::{normalize_question, ReuseCandidates};
use super::workbench::Fold;
use crate::{
    ports::{
        AccessReadPort, AiSessionReadPort, CommitBatch, ContentWrite, ExpectedStreamVersion,
        IdempotencyKey, IdempotencyRecord, JobProgress, ModelRequest, TopicSnapshotGuard,
    },
    AccessResult, ActorKind, AiSessionEvent, AiSessionState, AiSessionView, AskQuestion,
    ContentRef, DataProcessingApproved, DomainEvent, LedgerReaderPort, Principal,
    TopicAccessSnapshot, Uuid, WorkbenchSnapshot,
};
use ideapot_domain::ai_session::{
    budget_block, decide_automatic_question_output, AdmittedModelCall, BudgetBlock, ModelCallKind,
    AUTOMATIC_QUESTION_PURPOSE,
};
use ideapot_domain::automatic_questions::{
    decide_end, decide_propose_question, decide_record_answer, decide_reuse_answer, decide_start,
    decide_stop, AutomaticAnswer, AutomaticRunEnd, AutomaticRunError, AutomaticRunEvent,
    AutomaticRunState, AutomaticRunStatus, AutomaticRunsState,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    AiStaleReasonWire, AutomaticQuestionWire, AutomaticRunStatusWire, AutomaticRunWire,
    JobKindWire, ProgressStageWire,
};

const NOT_A_PERSON: &str = "Only a person can run automatic questions.";
const NO_ANSWER: &str = "Write an answer before sending it.";
/// Longest human answer, in characters.
const MAX_ANSWER_CHARS: usize = 4000;
/// Longest generated question, in characters.
const MAX_QUESTION_CHARS: usize = 1000;
/// Longest generated reason, in characters.
const MAX_REASON_CHARS: usize = 2000;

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
        | AutomaticRunError::DuplicateQuestion => AiSessionCommandError::Conflict,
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
        Err(AiSessionCommandError::Invalid(NOT_A_PERSON.into()))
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

/// Fails closed when this call was already admitted: it was charged and its
/// provider outcome is unknown, so it is never re-sent. An exact retry also
/// closes the run it belonged to when that run is still waiting for a result.
async fn refuse_if_admitted(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    owner: Uuid,
    call_key: &IdempotencyKey,
    request_digest: [u8; 32],
    session_id: Uuid,
    run_hint: Option<Uuid>,
) -> Result<(), AiSessionCommandError> {
    let Some(receipt) = ports
        .commit
        .lookup_idempotent(call_key, request_digest)
        .await
        .map_err(map_commit)?
    else {
        return Ok(());
    };
    let run = serde_json::from_slice::<AdmittedModelCall>(&receipt.result_bytes)
        .ok()
        .and_then(|admitted| admitted.run_id)
        .or(run_hint);
    if let Some(run_id) = run {
        interrupt_run(ports, principal, owner, session_id, run_id, call_key.key).await;
    }
    Err(AiSessionCommandError::CallInterrupted)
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
    refuse_if_admitted(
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
            key,
            call_key,
            digest: request_digest,
            kind: RunKind::Start,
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
    } = request;
    let model = &ports.model;
    let owner = principal_id(principal)?;
    require_person(principal)?;
    let answer = clean_text(&answer, MAX_ANSWER_CHARS)
        .ok_or_else(|| AiSessionCommandError::Invalid(NO_ANSWER.into()))?;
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
            if impact.is_stale(output.answer_ref.content_id) {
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

/// One model call of a run step and the recording of its question, under the
/// rule for a run that continues: when the next call is refused for good
/// before admission, nothing is in flight and the owner's client drops the
/// command, so the run ends as interrupted (the recorded answer stays)
/// instead of saying that it prepares a question.
async fn generate(
    ports: &AutomaticQuestionPorts<'_>,
    principal: &Principal,
    owner: Uuid,
    generation: Generation<'_>,
    progress: &dyn JobProgress,
) -> Result<AiSessionResult, AiSessionCommandError> {
    let (session_id, command_id) = (generation.session_id, generation.command_id);
    let continuing = match generation.kind {
        RunKind::Continue(run_id) => Some(run_id),
        RunKind::Start => None,
    };
    let outcome = generate_step(ports, principal, owner, generation, progress).await;
    if let (Some(run_id), Err(error)) = (continuing, &outcome) {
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

/// The one model call of a run step and the recording of its question. All
/// pre-admission refusals are uncharged; every error after a positive
/// admission is a charged variant and closes a still-generating run.
async fn generate_step(
    ports: &AutomaticQuestionPorts<'_>,
    principal: &Principal,
    owner: Uuid,
    generation: Generation<'_>,
    progress: &dyn JobProgress,
) -> Result<AiSessionResult, AiSessionCommandError> {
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
    let Generation {
        session_id,
        command_id,
        model_id,
        input_budget,
        key,
        call_key,
        digest: request_digest,
        kind,
        auth,
    } = generation;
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
    let (run_id, before_admission, continuing) = match kind {
        RunKind::Start => {
            let run_id = ids.next_uuid();
            let started = decide_start(
                &runs,
                session_id,
                run_id,
                owner,
                topic_id,
                topic_snapshot.facts.version,
            )
            .map_err(run_error)?;
            (
                run_id,
                started
                    .into_iter()
                    .map(AiSessionEvent::AutomaticRun)
                    .collect::<Vec<_>>(),
                None,
            )
        }
        RunKind::Continue(run_id) => {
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
            (run_id, Vec::new(), Some(run.clone()))
        }
    };
    if budget_block(&view.state) == Some(BudgetBlock::QuestionLimit) {
        return Err(AiSessionCommandError::BudgetExhausted);
    }
    let (approval, approval_position): (DataProcessingApproved, crate::LedgerPosition) = reader
        .current_data_processing()
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Denied)?;
    if !approval.permits("openai", model_id, "demo", topic_id) {
        return Err(AiSessionCommandError::Denied);
    }
    if budget_block(&view.state) == Some(BudgetBlock::SessionPaused) {
        return Err(AiSessionCommandError::BudgetExhausted);
    }
    progress
        .entered(
            JobKindWire::AutomaticQuestions,
            ProgressStageWire::ContextAssembly,
        )
        .await;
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
    let earlier = continuing
        .as_ref()
        .map(|run| earlier_answers(&view, run, &impact))
        .unwrap_or_default();
    let step = u32::try_from(continuing.as_ref().map_or(0, |run| run.questions.len()) + 1)
        .map_err(|_| AiSessionCommandError::Storage)?;
    let history_outputs: Vec<Uuid> = view
        .automatic_question_outputs
        .iter()
        .filter(|output| {
            earlier
                .iter()
                .any(|e| e.question_ref == output.question_ref)
        })
        .map(|output| output.answer_ref.content_id)
        .collect();
    let history_materials = impact.material_dependencies_for(&history_outputs);
    let context_versions =
        ContextAssembler::context_stream_versions_with_fold(&s1, &fold, owner, &history_materials);
    let perspective_records = ContextAssembler::perspectives_with_fold(&s1, owner, &fold);
    let mut candidates = Vec::with_capacity(2 + earlier.len() * 2);
    for reference in [&topic.title, &topic.purpose] {
        candidates.push(crate::EvidenceCandidate {
            reference: reference.clone(),
            topic_id,
            private_owner: None,
            shared_recipients: Default::default(),
            event_id: None,
        });
    }
    for exchange in &earlier {
        for reference in [&exchange.question_ref, &exchange.answer_ref] {
            candidates.push(crate::EvidenceCandidate {
                reference: reference.clone(),
                topic_id,
                private_owner: Some(owner),
                shared_recipients: Default::default(),
                event_id: None,
            });
        }
    }
    for record in &perspective_records {
        candidates.extend(record.candidates.iter().cloned());
    }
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
        content
            .get(&topic.title)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Storage)?
    } else {
        String::new()
    };
    let purpose = if allowed(&topic.purpose) {
        content
            .get(&topic.purpose)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Storage)?
    } else {
        String::new()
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
            if !approval.permits("openai", model_id, "demo", candidate.topic_id) {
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
    let exchanges: Vec<AutomaticExchange<'_>> = earlier
        .iter()
        .map(|exchange| AutomaticExchange {
            question_ref: exchange.question_ref.clone(),
            answer_ref: exchange.answer_ref.clone(),
            question: &exchange.question,
            answer: &exchange.answer,
        })
        .collect();
    let mut context = ContextAssembler::automatic_question(AutomaticQuestionInput {
        title: &title,
        purpose: &purpose,
        evidence,
        fixed: &[topic.title.clone(), topic.purpose.clone()],
        perspectives,
        step,
        exchanges: &exchanges,
        input_budget,
        approval: &approval,
        model_id,
    })?;
    drop(exchanges);

    // Report the model wait before the last checks, never between them and
    // the provider call.
    progress
        .entered(
            JobKindWire::AutomaticQuestions,
            ProgressStageWire::ModelWait,
        )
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
        .current_data_processing()
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Denied)?;
    if !refreshed_approval.permits("openai", model_id, "demo", topic_id) {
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
    let admitted = call_model(
        model_ports,
        principal,
        ModelCallSlot {
            key: &call_key,
            request_digest,
            state: &view.state,
            session_version: view.version,
            kind: ModelCallKind::AutomaticQuestions,
            run_id: Some(run_id),
            guard: TopicSnapshotGuard::approval_only(topic_id, approval_position),
            expected_versions: expected_versions(&context_versions),
            before_admission,
        },
        ModelRequest {
            model_id: model_id.to_owned(),
            prompt: std::mem::take(&mut context.prompt),
            purpose: AUTOMATIC_QUESTION_PURPOSE.to_owned(),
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
            }
            return Err(error);
        }
    };

    // The call is charged: every failure from here on keeps the debit.
    let outcome = async {
        progress
            .entered(
                JobKindWire::AutomaticQuestions,
                ProgressStageWire::Recording,
            )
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
            .current_data_processing()
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Denied)?;
        if !commit_approval.permits("openai", model_id, "demo", topic_id) {
            return Err(AiSessionCommandError::Denied);
        }
        let result_approval_position = approval_position.max(commit_approval_position);
        // The session as the admission left it, and any later change to it.
        let output_view = reader
            .session_content(session_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        let proposal = answer
            .automatic_question
            .ok_or(AiSessionCommandError::InvalidModelResponse)?;
        let question = clean_text(&proposal.question, MAX_QUESTION_CHARS)
            .ok_or(AiSessionCommandError::InvalidModelResponse)?;
        let reason = clean_text(&proposal.reason, MAX_REASON_CHARS)
            .ok_or(AiSessionCommandError::InvalidModelResponse)?;
        let mut run_state = runs_state(&output_view);
        let output_impact = AiImpact::evaluate(owner, &s2, &output_view);
        // The same question already answered in this run is covered by that
        // answer while it is still current; otherwise an exact 4.3 match of
        // the owner's own fresh answer covers it. Judged right before the
        // recording, never before the call.
        let normalized = normalize_question(&question);
        let covered_in_run = run_state.run(run_id).and_then(|run| {
            earlier_answers(&output_view, run, &output_impact)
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
        let question_ref = ContentRef {
            content_id: ids.next_uuid(),
            version: 1,
        };
        let answer_ref = ContentRef {
            content_id: ids.next_uuid(),
            version: 1,
        };
        let question_id = ids.next_uuid();
        let command = AskQuestion {
            session_id,
            owner_id: owner,
            question: question_ref.clone(),
            answer: answer_ref.clone(),
            used_content: context.used_content,
            used_event_ids: context.used_event_ids,
            model_id: model_id.to_owned(),
            assembly_version: AUTOMATIC_QUESTION_ASSEMBLY_VERSION.to_owned(),
            authorization_position: i64::try_from(
                topic_access.authorization_position.max(approval_position),
            )
            .map_err(|_| AiSessionCommandError::Storage)?,
            excluded_count: context.excluded_count,
            excluded_reason: context.excluded_reason,
            facilitation_mode: None,
        };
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
        // The admitted call may have used the last slot; the proposal is then
        // recorded first and the run ends exhausted, its question still open.
        let end = if output_view.state.questions_used >= output_view.state.question_limit {
            Some(AutomaticRunEnd::Exhausted)
        } else if reuse.is_some() {
            Some(AutomaticRunEnd::Completed)
        } else {
            None
        };
        if let Some(status) = end {
            run_events.extend(
                decide_end(&run_state, session_id, run_id, owner, status).map_err(run_error)?,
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
        let result = result_of(&output_view.state, output_view.state.questions_used);
        let result_bytes =
            serde_json::to_vec(&result).map_err(|_| AiSessionCommandError::Storage)?;
        let mut versions = expected_versions(&context_versions);
        versions.push(ExpectedStreamVersion {
            stream_id: session_id,
            version: output_view.version,
        });
        let receipt = commit
            .commit(CommitBatch {
                topic_guard: Some(TopicSnapshotGuard::approval_only(
                    topic_id,
                    result_approval_position,
                )),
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
        decode_result(
            receipt.result_bytes,
            receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
        )
    }
    .await;
    match outcome {
        Ok(result) => Ok(result),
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
            AiStaleReasonWire::SourceWithdrawn | AiStaleReasonWire::OriginalLocationUnavailable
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
        .filter(|output| source_revoked(&impact.stale(output.answer_ref.content_id)))
        .map(|output| key(&output.question_ref))
        .collect();
    loop {
        let before = revoked.len();
        for output in &view.automatic_question_outputs {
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
                        && matches!(
                            run.state.status,
                            AutomaticRunStatus::WaitingForAnswer | AutomaticRunStatus::Exhausted
                        )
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
                        answerable,
                    }
                })
                .collect(),
        })
        .collect()
}
