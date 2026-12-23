// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The single path into a model provider: one atomic, durable budget
//! admission per unique server call id (AD-10), then exactly one provider
//! dispatch. The debit is kept whatever the provider or the later result
//! write does; nothing here retries either.
//!
//! Dispatch is ordered against a withdrawal of the same approval key by a
//! dispatch gate (see `acquire_dispatch_gate`): once a withdrawal has
//! succeeded, no call of that key that has not yet entered the provider
//! reaches it.

use super::ai_session::{map_commit, principal_id, record, AiSessionCommandError};
use crate::{
    ports::{
        CommandExecutionGuard, CommitBatch, CommitPort, ExpectedStreamVersion, IdempotencyKey,
        IdempotencyRecord, ModelRequest, PortError, TopicSnapshotGuard,
    },
    AiSessionModelPorts, DomainEvent, ModelAnswer, ModelError, Principal,
};
use ideapot_domain::ai_session::{
    decide_admit_model_call, AdmittedModelCall, AiSessionError, AiSessionEvent, AiSessionState,
    ModelCallKind,
};
use ideapot_kernel::Uuid;
use std::task::Poll;

/// Everything one admission commits, frozen by the caller before the call.
///
/// `key` is the admission key: the caller's principal, scope and client id
/// under a command type distinct from the root command's. `guard` is the
/// caller's frozen topic guard (with the approval position) and
/// `expected_versions` its context stream versions; the session stream at
/// `session_version` is added when the caller did not list it.
pub(crate) struct ModelCallSlot<'a> {
    pub key: &'a IdempotencyKey,
    pub request_digest: [u8; 32],
    pub state: &'a AiSessionState,
    pub session_version: u64,
    pub kind: ModelCallKind,
    pub run_id: Option<Uuid>,
    pub guard: TopicSnapshotGuard,
    pub expected_versions: Vec<ExpectedStreamVersion>,
    /// Owner-only automatic-run events (Started, authorized AnswerRecorded)
    /// committed before the admission in the same batch; empty for manual calls.
    pub before_admission: Vec<AiSessionEvent>,
}

/// Fails closed when an admission receipt already exists for `key`: the call
/// was charged and its provider outcome is unknown, so it is never re-sent.
/// Callers check their result receipt first. A lookup failure is a refusal
/// before admission.
pub(crate) async fn ensure_not_admitted(
    commit: &dyn CommitPort,
    key: &IdempotencyKey,
    request_digest: [u8; 32],
) -> Result<(), AiSessionCommandError> {
    match commit
        .lookup_idempotent(key, request_digest)
        .await
        .map_err(map_commit)?
    {
        None => Ok(()),
        Some(_) => Err(AiSessionCommandError::CallInterrupted),
    }
}

/// The dispatch gate of one `(provider, purpose)`: a lock a withdrawal or
/// replacement of an approval of that pair holds from its read to its commit
/// and a dispatch holds from its approval re-check until the provider future
/// was entered. It is never held across the provider's response, so a slow
/// provider does not delay a withdrawal. It is not per topic so one operator
/// approval of many topics takes one gate. The commit port draws it from a
/// pool apart from the command guards the caller holds (PG), and it is as
/// wide as they are: all instances sharing a Postgres database (advisory
/// lock), all processes sharing a Turso guard directory, or one process for
/// process-local locking and the memory store.
pub(crate) async fn acquire_dispatch_gate(
    commit: &dyn CommitPort,
    provider: &str,
    purpose: &str,
) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
    commit
        .acquire_dispatch_gate(&IdempotencyKey {
            principal_id: Uuid::nil(),
            command_type: "ModelDispatchGate".into(),
            scope_marker: format!("{provider}/{purpose}"),
            key: Uuid::nil(),
        })
        .await
}

/// Admits one call (one atomic debit of the session budget) and, only when
/// that commit succeeded and its receipt carries the call id just attempted,
/// enters the provider once. Under the approval key's dispatch gate it first
/// re-reads the approval: a withdrawal (or change) that committed after the
/// admission refuses the call, charged, without a provider call. It then
/// re-checks the slot's guard and stream versions (`verify_snapshot`), so a
/// deletion request or share stop of what the request carries refuses it the
/// same way. Every error after a positive admission is charged.
pub(crate) async fn call_model(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    slot: ModelCallSlot<'_>,
    request: ModelRequest,
) -> Result<(AdmittedModelCall, ModelAnswer), AiSessionCommandError> {
    let ModelCallSlot {
        key,
        request_digest,
        state,
        session_version,
        kind,
        run_id,
        guard,
        mut expected_versions,
        before_admission,
    } = slot;
    let owner = principal_id(principal)?;
    let topic_id = guard.topic_id;
    let (provider, purpose) = guard
        .approval_key
        .clone()
        .ok_or(AiSessionCommandError::Storage)?;
    let model_id = request.model_id.clone();
    let call_id = ports.ids.next_uuid();
    let events =
        decide_admit_model_call(state, owner, call_id, key.key, kind, run_id).map_err(|error| {
            match error {
                AiSessionError::BudgetExhausted => AiSessionCommandError::BudgetExhausted,
                AiSessionError::OwnerMismatch | AiSessionError::SessionMissing => {
                    AiSessionCommandError::NotFound
                }
                _ => AiSessionCommandError::Denied,
            }
        })?;
    let candidate =
        AdmittedModelCall::from_events(&events).ok_or(AiSessionCommandError::Storage)?;
    let result_bytes =
        serde_json::to_vec(&candidate).map_err(|_| AiSessionCommandError::Storage)?;
    let session_id = state.session_id;
    let mut session_listed = false;
    for expected in &expected_versions {
        if expected.stream_id == session_id {
            if expected.version != session_version {
                return Err(AiSessionCommandError::Conflict);
            }
            session_listed = true;
        }
    }
    if !session_listed {
        expected_versions.push(ExpectedStreamVersion {
            stream_id: session_id,
            version: session_version,
        });
    }
    // What the result commit will be judged against, less the session stream
    // the admission itself advances: the dispatch re-checks it.
    let dispatch_guard = guard.clone();
    let dispatch_versions: Vec<ExpectedStreamVersion> = expected_versions
        .iter()
        .filter(|expected| expected.stream_id != session_id)
        .map(|expected| ExpectedStreamVersion {
            stream_id: expected.stream_id,
            version: expected.version,
        })
        .collect();
    let recorded = before_admission
        .into_iter()
        .chain(events)
        .map(|event| {
            record(
                DomainEvent::AiSession(event),
                principal,
                session_id,
                ports.ids,
                ports.clock,
                key.key,
            )
        })
        .collect();
    let receipt = ports
        .commit
        .commit(CommitBatch {
            topic_guard: Some(guard),
            expected_versions,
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
        .map_err(|error| match error {
            // Unavailable may have committed: the debit and prefix events are
            // possibly durable, so the outcome is unknown, never retried here.
            PortError::Unavailable(_) => AiSessionCommandError::CallInterrupted,
            definite => map_commit(definite),
        })?;
    let admitted: AdmittedModelCall = serde_json::from_slice(&receipt.result_bytes)
        .map_err(|_| AiSessionCommandError::CallInterrupted)?;
    if admitted.call_id != candidate.call_id {
        // A prior attempt under this key was charged; its outcome is unknown.
        return Err(AiSessionCommandError::CallInterrupted);
    }
    // The gate orders this dispatch against a withdrawal of the same key.
    // The provider future is entered (polled once) under the gate and then
    // awaited without it.
    let gate = acquire_dispatch_gate(ports.commit, &provider, &purpose)
        .await
        .map_err(|_| AiSessionCommandError::CallInterrupted)?;
    let in_force = ports
        .reader
        .current_data_processing(topic_id, &provider, &purpose)
        .await
        .map_err(|_| AiSessionCommandError::CallInterrupted)?
        .is_some_and(|(approval, _)| approval.permits(&provider, &model_id, &purpose, topic_id));
    if !in_force {
        return Err(AiSessionCommandError::CallDenied);
    }
    // The same guard and stream versions the admission and the result commit
    // are judged by: a deletion request, share stop or other change of what
    // the request carries, committed after the admission, refuses the call
    // here, charged, with no provider call.
    // The returned hold excludes ledger commits: it is released right after
    // the first poll of the provider future, never across the response await.
    let snapshot_hold = ports
        .commit
        .verify_snapshot(Some(&dispatch_guard), &dispatch_versions)
        .await
        .map_err(|error| match error {
            PortError::Conflict => AiSessionCommandError::CallConflict,
            _ => AiSessionCommandError::CallInterrupted,
        })?;
    let mut dispatch = ports.model.answer(request);
    let entered = std::future::poll_fn(|cx| Poll::Ready(dispatch.as_mut().poll(cx))).await;
    drop(snapshot_hold);
    drop(gate);
    let answer = match entered {
        Poll::Ready(outcome) => outcome,
        Poll::Pending => dispatch.await,
    }
    .map_err(|error| match error {
        ModelError::Unavailable | ModelError::InvalidResponse => {
            AiSessionCommandError::CallUnavailable
        }
    })?;
    Ok((admitted, answer))
}

/// Maps an error raised after a positive admission to its charged variant.
/// Already-charged errors pass through.
pub(crate) fn charged(error: AiSessionCommandError) -> AiSessionCommandError {
    match error {
        AiSessionCommandError::CallInterrupted
        | AiSessionCommandError::CallConflict
        | AiSessionCommandError::CallDenied
        | AiSessionCommandError::CallUnavailable => error,
        AiSessionCommandError::NotFound
        | AiSessionCommandError::Unauthenticated
        | AiSessionCommandError::Denied
        | AiSessionCommandError::BudgetExhausted
        | AiSessionCommandError::Invalid(_) => AiSessionCommandError::CallDenied,
        AiSessionCommandError::Conflict => AiSessionCommandError::CallConflict,
        AiSessionCommandError::Storage => AiSessionCommandError::CallInterrupted,
        AiSessionCommandError::ModelUnavailable | AiSessionCommandError::InvalidModelResponse => {
            AiSessionCommandError::CallUnavailable
        }
    }
}
