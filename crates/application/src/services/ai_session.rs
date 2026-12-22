// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Private AI session command handlers.

use super::answer_receipt::AnswerReceipt;
use super::data_processing::{MODEL_PROVIDER, MODEL_PURPOSE};
use super::model_admission::{call_model, charged, ensure_not_admitted, ModelCallSlot};
use crate::{
    canonicalize,
    ports::{
        AccessReadPort, AiSessionReadPort, ClockPort, CommitBatch, CommitPort, ContentStorePort,
        ContentWrite, ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, JobProgress,
        ModelPort, ModelRequest, NoProgress, PortError,
    },
    AiSessionEvent, AskQuestion, DataProcessingApprovalSet, DomainEvent, IdPort, ModelAnswer,
    OpenAiSession, Principal, RaiseQuestionLimit, RecordedDomainEvent, ResumeAiSession,
};
use ideapot_domain::ai_session::ModelCallKind;
use ideapot_kernel::{
    hashchain::{EventHeader, EventId},
    sha2::{Digest, Sha256},
    Uuid,
};
use ideapot_wire::{JobKindWire, ProgressStageWire};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSessionResult {
    pub session_id: Uuid,
    pub topic_id: Uuid,
    pub remaining: u32,
    pub answer: Option<ModelAnswer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facilitation_mode: Option<String>,
    pub cursor: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiSessionCommandError {
    Unauthenticated,
    NotFound,
    Denied,
    BudgetExhausted,
    Conflict,
    Storage,
    ModelUnavailable,
    InvalidModelResponse,
    /// Admission may already have spent budget; only exact confirmation is safe.
    CallInterrupted,
    /// The call spent budget but the judged context changed before recording.
    CallConflict,
    /// The call spent budget but access or processing approval was lost.
    CallDenied,
    /// The admitted provider call did not produce a usable output.
    CallUnavailable,
    Invalid(String),
}
impl core::fmt::Display for AiSessionCommandError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Unauthenticated => "unauthenticated",
            Self::NotFound => "not found",
            Self::Denied => "request denied",
            Self::BudgetExhausted => "question budget exhausted",
            Self::Conflict => "command conflicts with prior state",
            Self::Storage => "storage unavailable",
            Self::ModelUnavailable => "model unavailable",
            Self::InvalidModelResponse => "invalid model response",
            Self::CallInterrupted => "admitted model call has no confirmed result",
            Self::CallConflict => "admitted model call conflicted before recording",
            Self::CallDenied => "admitted model call lost permission before recording",
            Self::CallUnavailable => "admitted model call did not return a usable result",
            Self::Invalid(reason) => reason,
        })
    }
}
impl std::error::Error for AiSessionCommandError {}

/// The ports a model-calling session command reads, calls and commits through.
#[derive(Clone, Copy)]
pub struct AiSessionModelPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reader: &'a dyn AiSessionReadPort,
    pub workbench: &'a dyn crate::WorkbenchReadPort,
    pub content: &'a dyn ContentStorePort,
    pub model: &'a dyn ModelPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// The ports a session command without a model call reads and commits through.
#[derive(Clone, Copy)]
pub struct AiSessionCommandPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reader: &'a dyn AiSessionReadPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// One private question: the session, the command id, the question and its
/// optional objection focus and facilitation mode, and the model settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskQuestionRequest<'a> {
    pub session_id: Uuid,
    pub command_id: Uuid,
    pub question: String,
    pub objection_id: Option<Uuid>,
    pub facilitation_mode: Option<String>,
    pub model_id: &'a str,
    pub input_budget: Option<u32>,
}

/// One share summary: the selected turns and materials and the model settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposeSummaryRequest<'a> {
    pub session_id: Uuid,
    pub command_id: Uuid,
    pub turn_ids: Vec<Uuid>,
    pub material_ids: Vec<Uuid>,
    pub model_id: &'a str,
    pub input_budget: Option<u32>,
}

/// One private insight recorded in a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordInsightRequest {
    pub session_id: Uuid,
    pub command_id: Uuid,
    pub body: String,
}

/// One operator raise of a session's question limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaiseQuestionLimitRequest {
    pub session_id: Uuid,
    pub new_limit: u32,
    pub command_id: Uuid,
}

pub async fn open_ai_session(
    commit: &dyn CommitPort,
    reader: &dyn AiSessionReadPort,
    ids: &dyn IdPort,
    clock: &dyn ClockPort,
    principal: &Principal,
    topic_id: Uuid,
    question_limit: Option<u32>,
) -> Result<AiSessionResult, AiSessionCommandError> {
    let owner = principal_id(principal)?;
    let topic_snapshot = reader
        .topic_access_snapshot(topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let topic_access =
        super::access::AccessService::<dyn AccessReadPort>::topic_decision(owner, &topic_snapshot);
    if !topic_access.allowed {
        return Err(AiSessionCommandError::NotFound);
    }
    let limit = question_limit
        .filter(|value| *value > 0)
        .ok_or(AiSessionCommandError::Denied)?;
    for (session_id, session_owner) in reader
        .session_facts_for_topic(topic_id)
        .await
        .map_err(map_commit)?
    {
        if super::access::AccessService::<dyn AccessReadPort>::session_decision(
            owner,
            &topic_snapshot,
            session_owner,
        )
        .allowed
        {
            let view = reader
                .session_content(session_id)
                .await
                .map_err(map_commit)?
                .ok_or(AiSessionCommandError::NotFound)?;
            return Ok(existing_session_result(view, topic_id));
        }
    }
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "OpenAiSession".into(),
        scope_marker: topic_id.to_string(),
        key: topic_id,
    };
    let digest = hash(&[topic_id.as_bytes(), limit.to_be_bytes().as_slice()].concat());
    if let Some(receipt) = commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit)?
    {
        return decode_result(
            receipt.result_bytes,
            receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
        );
    }
    let topic = reader
        .topic_content(topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let session_id = ids.next_uuid();
    let command = OpenAiSession {
        session_id,
        topic_id,
        owner_id: owner,
        title: topic.title,
        purpose: topic.purpose,
        question_limit: limit,
    };
    let event = ideapot_domain::ai_session::decide_open(command)
        .map_err(|_| AiSessionCommandError::Denied)?
        .into_iter()
        .next()
        .ok_or(AiSessionCommandError::Storage)?;
    let recorded = record(
        DomainEvent::AiSession(event),
        principal,
        session_id,
        ids,
        clock,
        key.key,
    );
    let result = AiSessionResult {
        session_id,
        topic_id,
        remaining: limit,
        answer: None,
        facilitation_mode: None,
        cursor: String::new(),
    };
    let result_bytes = serde_json::to_vec(&result).map_err(|_| AiSessionCommandError::Storage)?;
    let receipt = commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: topic_id,
                    version: topic_access.topic_version,
                },
                ExpectedStreamVersion {
                    stream_id: session_id,
                    version: 0,
                },
            ],
            events: vec![recorded],
            content_writes: vec![],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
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

pub async fn ask_question(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    request: AskQuestionRequest<'_>,
) -> Result<AiSessionResult, AiSessionCommandError> {
    ask_question_with_progress(ports, principal, request, &NoProgress).await
}

/// [`ask_question`] reporting each stage it enters to `progress`: context
/// assembly once authorization, limit and approval have passed; model wait
/// once the context is assembled, before the last checks of access, context
/// and approval that precede the model call; recording once the model has
/// answered. A refusal before authorization, a replayed command and a failure
/// end the stages where they occur.
pub async fn ask_question_with_progress(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    request: AskQuestionRequest<'_>,
    progress: &dyn JobProgress,
) -> Result<AiSessionResult, AiSessionCommandError> {
    let AiSessionModelPorts {
        commit,
        reader,
        workbench,
        content,
        ids,
        clock,
        ..
    } = *ports;
    let AskQuestionRequest {
        session_id,
        command_id,
        question,
        objection_id,
        facilitation_mode,
        model_id,
        input_budget,
    } = request;
    let owner = principal_id(principal)?;
    if facilitation_mode.as_deref().is_some_and(|mode| {
        !matches!(
            mode,
            "clarification"
                | "conflict_detection"
                | "minority_views"
                | "insight_generation"
                | "socratic"
        )
    }) {
        return Err(AiSessionCommandError::Invalid(
            "unknown facilitation mode".into(),
        ));
    }
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "AskQuestion".into(),
        scope_marker: session_id.to_string(),
        key: command_id,
    };
    let mut request_hash = Sha256::new();
    request_hash.update(session_id.as_bytes());
    request_hash.update(question.as_bytes());
    if let Some(id) = objection_id {
        request_hash.update([0xff]);
        request_hash.update(id.as_bytes());
    }
    if let Some(mode) = &facilitation_mode {
        request_hash.update([0xfe]);
        request_hash.update(mode.as_bytes());
    }
    let digest = request_hash.finalize().into();
    // Hold the scoped identity across lookup, provider I/O, and the atomic
    // commit so only one concurrent request can invoke the model.
    let _command_guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    if let Some(receipt) = commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit)?
    {
        let receipt = decode_answer_receipt(
            receipt.result_bytes,
            receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
        )?;
        return present_result(reader, workbench, content, owner, command_id, receipt).await;
    }
    let input_budget = input_budget
        .filter(|budget| *budget > 0)
        .ok_or(AiSessionCommandError::Denied)?;
    let (session_state, _) = reader
        .session_facts(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let topic_snapshot = reader
        .topic_access_snapshot(session_state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let topic_access = super::access::AccessService::<dyn AccessReadPort>::session_decision(
        owner,
        &topic_snapshot,
        session_state.owner_id,
    );
    if !topic_access.allowed {
        return Err(AiSessionCommandError::NotFound);
    }
    let admission_key = admission_key(&key);
    ensure_not_admitted(commit, &admission_key, digest).await?;
    let mut view = reader
        .session_content(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if view.state.questions_used >= view.state.question_limit {
        return Err(AiSessionCommandError::BudgetExhausted);
    }
    let (approval, approval_position): (DataProcessingApprovalSet, crate::LedgerPosition) = reader
        .current_data_processing(view.state.topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Denied)?;
    if !approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, view.state.topic_id) {
        return Err(AiSessionCommandError::Denied);
    }
    if view.state.exhausted && !view.state.resumed {
        return Err(AiSessionCommandError::BudgetExhausted);
    }
    progress
        .entered(
            JobKindWire::PrivateQuestion,
            ProgressStageWire::ContextAssembly,
        )
        .await;
    let question_ref = crate::ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    };
    let answer_ref = crate::ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    };
    let question_event_id = ids.next_event_id();
    // The current topic title and purpose, not the snapshot taken when the
    // session opened; a revision after this read changes the topic version,
    // which the re-check below and the commit's expected version both catch.
    let topic = reader
        .topic_content(view.state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let workbench_snapshot = workbench
        .workbench_snapshot(view.state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if workbench_snapshot.access.facts.version != topic_snapshot.facts.version {
        return Err(AiSessionCommandError::Conflict);
    }
    let impact = super::ai_impact::AiImpact::evaluate(owner, &workbench_snapshot, &view);
    view.turns.retain(|turn| {
        !impact.is_stale(turn.answer_ref.content_id)
            && !impact.is_connector_derived(turn.answer_ref.content_id)
    });
    let sent_outputs: Vec<Uuid> = view
        .turns
        .iter()
        .map(|turn| turn.answer_ref.content_id)
        .collect();
    let history_materials = impact.material_dependencies_for(&sent_outputs);
    // The materials the sent answers recorded as inputs, whoever can read
    // them: a deletion request for one of them refuses the call even though
    // no pinned stream of the context carries it.
    let deletion_roots = super::ai_impact::AiImpact::provenance_roots(
        owner,
        &workbench_snapshot,
        &view,
        &sent_outputs,
    );
    let context_versions =
        super::context_assembler::ContextAssembler::private_context_stream_versions(
            &workbench_snapshot,
            owner,
            &history_materials,
            objection_id,
        );
    // A record whose citation lineage rests on an original whose deletion was
    // requested is withheld like a connector-derived one (8.36 exclusion).
    let perspective_fold = super::workbench::Fold::from_snapshot(&workbench_snapshot);
    let carried = super::context_assembler::ContextAssembler::perspectives_unrequested(
        &workbench_snapshot,
        owner,
        &perspective_fold,
    );
    let withheld = carried.markers();
    let mut perspective_records = carried.records;
    if let Some(id) = objection_id {
        let objection = super::context_assembler::ContextAssembler::selected_objection(
            &workbench_snapshot,
            owner,
            id,
        )
        .ok_or(AiSessionCommandError::NotFound)?;
        // Judged after the objection proved readable, so an unreadable or
        // unknown id stays a plain `NotFound`. An objection on a connector
        // source, or on a claim whose citation lineage rests on an original
        // whose deletion was requested (8.36), is refused before any
        // provider call.
        if super::context_assembler::ContextAssembler::objection_rests_on_unsent_source(
            &workbench_snapshot,
            id,
        ) || super::context_assembler::ContextAssembler::objection_rests_on_requested_lineage(
            &workbench_snapshot,
            owner,
            &perspective_fold,
            id,
        ) {
            return Err(AiSessionCommandError::Invalid(
                super::context_assembler::SOURCE_NOT_SENT.into(),
            ));
        }
        perspective_records.insert(0, objection);
    }
    let mut evidence_candidates = Vec::with_capacity(3 + view.turns.len() * 2);
    evidence_candidates.push(crate::EvidenceCandidate {
        reference: topic.title.clone(),
        topic_id: view.state.topic_id,
        private_owner: None,
        shared_recipients: Default::default(),
        event_id: None,
    });
    evidence_candidates.push(crate::EvidenceCandidate {
        reference: topic.purpose.clone(),
        topic_id: view.state.topic_id,
        private_owner: None,
        shared_recipients: Default::default(),
        event_id: None,
    });
    evidence_candidates.push(crate::EvidenceCandidate {
        reference: question_ref.clone(),
        topic_id: view.state.topic_id,
        private_owner: Some(owner),
        shared_recipients: Default::default(),
        event_id: Some(question_event_id),
    });
    for turn in &view.turns {
        evidence_candidates.push(crate::EvidenceCandidate {
            reference: turn.question_ref.clone(),
            topic_id: view.state.topic_id,
            private_owner: Some(owner),
            shared_recipients: Default::default(),
            event_id: Some(turn.event_id),
        });
        evidence_candidates.push(crate::EvidenceCandidate {
            reference: turn.answer_ref.clone(),
            topic_id: view.state.topic_id,
            private_owner: Some(owner),
            shared_recipients: Default::default(),
            event_id: Some(turn.event_id),
        });
    }
    for record in &perspective_records {
        evidence_candidates.extend(record.candidates.iter().cloned());
    }
    let evidence = super::access::AccessService::<dyn AccessReadPort>::filter_evidence_snapshot(
        owner,
        evidence_candidates,
        std::slice::from_ref(&topic_snapshot),
    );
    let title = if evidence
        .allowed
        .iter()
        .any(|candidate| candidate.reference == topic.title)
    {
        content
            .get(&topic.title)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Storage)?
    } else {
        String::new()
    };
    let purpose = if evidence
        .allowed
        .iter()
        .any(|candidate| candidate.reference == topic.purpose)
    {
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
    let context = super::context_assembler::ContextAssembler::private_question(
        super::context_assembler::PrivateQuestionInput {
            session: &view,
            title: &title,
            purpose: &purpose,
            question: &question,
            evidence,
            fixed: &[
                topic.title.clone(),
                topic.purpose.clone(),
                question_ref.clone(),
            ],
            perspectives,
            withheld,
            input_budget,
            approval: &approval,
            model_id,
            facilitation_mode: facilitation_mode.as_deref(),
        },
    )?;
    // Report the model wait before the last checks, never between them and
    // the provider call: reporting may await I/O of its own (the server's
    // sink checks access before each frame), and nothing may pause between
    // the approval re-check below and the outbound transmission.
    progress
        .entered(JobKindWire::PrivateQuestion, ProgressStageWire::ModelWait)
        .await;
    let refreshed_snapshot = reader
        .topic_access_snapshot(view.state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Conflict)?;
    if refreshed_snapshot.facts.version != topic_snapshot.facts.version
        || !super::access::AccessService::<dyn AccessReadPort>::session_decision(
            owner,
            &refreshed_snapshot,
            view.state.owner_id,
        )
        .allowed
    {
        return Err(AiSessionCommandError::Conflict);
    }
    // Re-check only authorized context dependencies immediately before inference.
    let refreshed_workbench = workbench
        .workbench_snapshot(view.state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Conflict)?;
    if super::context_assembler::ContextAssembler::private_context_stream_versions(
        &refreshed_workbench,
        owner,
        &history_materials,
        objection_id,
    ) != context_versions
    {
        return Err(AiSessionCommandError::Conflict);
    }
    // An answer whose original was asked to be deleted while the context was
    // read never reaches the model, whoever may read that original.
    {
        let refreshed_impact =
            super::ai_impact::AiImpact::evaluate(owner, &refreshed_workbench, &view);
        if sent_outputs
            .iter()
            .any(|output| refreshed_impact.withholds(*output))
        {
            return Err(AiSessionCommandError::Conflict);
        }
    }
    let admission_fence = refreshed_workbench.access.authorization_position;
    // Re-adjudicate the processing approval immediately before the provider
    // call, after every potentially blocking read: content and snapshot
    // reads, and the progress report above, can pause long enough for a
    // revocation to land, and a withdrawn approval must block the outbound
    // transmission. These checks are the last awaits before the call.
    let (refreshed_approval, refreshed_approval_position) = reader
        .current_data_processing(view.state.topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Denied)?;
    if !refreshed_approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, view.state.topic_id) {
        return Err(AiSessionCommandError::Denied);
    }
    let approval_position = approval_position.max(refreshed_approval_position);
    let topic_guard = |position, fence| {
        let guard = match objection_id {
            Some(id) => crate::TopicSnapshotGuard::material_grants(
                view.state.topic_id,
                workbench_snapshot.access.authorization_position,
                owner,
                super::context_assembler::ContextAssembler::objection_grant_materials(
                    &workbench_snapshot,
                    id,
                ),
            )
            .with_approval(MODEL_PROVIDER, MODEL_PURPOSE, position),
            None => crate::TopicSnapshotGuard::approval_only(
                view.state.topic_id,
                MODEL_PROVIDER,
                MODEL_PURPOSE,
                position,
            ),
        };
        guard.with_deletion_roots(fence, deletion_roots.clone())
    };
    let (admitted, mut answer) = call_model(
        ports,
        principal,
        ModelCallSlot {
            key: &admission_key,
            request_digest: digest,
            state: &view.state,
            session_version: view.version,
            kind: ModelCallKind::PrivateQuestion,
            run_id: None,
            guard: topic_guard(approval_position, admission_fence),
            expected_versions: stream_pins(&context_versions),
            before_admission: Vec::new(),
        },
        ModelRequest {
            model_id: model_id.to_owned(),
            instructions: context.instructions,
            data: context.data,
            purpose: "private-question".to_owned(),
            topic_id: view.state.topic_id,
        },
    )
    .await?;
    let receipt = async {
        progress
            .entered(JobKindWire::PrivateQuestion, ProgressStageWire::Recording)
            .await;
        let refreshed_workbench = workbench
            .workbench_snapshot(view.state.topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Conflict)?;
        if super::context_assembler::ContextAssembler::private_context_stream_versions(
            &refreshed_workbench,
            owner,
            &history_materials,
            objection_id,
        ) != context_versions
        {
            return Err(AiSessionCommandError::Conflict);
        }
        // A request that arrived while the model ran wins over an answer it
        // was sent with, whoever may read the original.
        {
            let refreshed_impact =
                super::ai_impact::AiImpact::evaluate(owner, &refreshed_workbench, &view);
            if sent_outputs
                .iter()
                .any(|output| refreshed_impact.withholds(*output))
            {
                return Err(AiSessionCommandError::Conflict);
            }
        }
        let result_fence = refreshed_workbench.access.authorization_position;
        let reasoned_follow_up = objection_id.is_some()
            && answer.follow_up.as_ref().is_some_and(|follow_up| {
                !follow_up.question.trim().is_empty() && !follow_up.reason.trim().is_empty()
            });
        if answer.evidence.is_empty()
            && answer.hypotheses.is_empty()
            && answer.unknowns.is_empty()
            && !reasoned_follow_up
        {
            return Err(AiSessionCommandError::InvalidModelResponse);
        }
        answer.inaccessible_evidence_count = context.excluded_count;
        answer.partial_perspective = context.partial_perspective;
        answer.stale.clear();
        answer.coverage.clear();
        answer.key_questions.clear();
        answer.clarification = None;
        answer.claim_draft = None;
        answer.automatic_question = None;
        answer.automatic_review = None;
        answer.automatic_context_check = None;
        answer.expert_suggestion = None;
        let output = serde_json::to_string(&answer)
            .map_err(|_| AiSessionCommandError::InvalidModelResponse)?;
        let (fresh_state, fresh_version) = reader
            .session_facts(session_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        if fresh_version != view.version + 1 + u64::from(admitted.used == view.state.question_limit)
        {
            return Err(AiSessionCommandError::Conflict);
        }
        let (final_approval, final_position) = reader
            .current_data_processing(view.state.topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Denied)?;
        if !final_approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, view.state.topic_id) {
            return Err(AiSessionCommandError::Denied);
        }
        let result_approval_position = approval_position.max(final_position);
        let command = AskQuestion {
            session_id,
            owner_id: owner,
            question: question_ref.clone(),
            answer: answer_ref.clone(),
            used_content: context.used_content,
            used_event_ids: context.used_event_ids,
            model_id: model_id.to_owned(),
            assembly_version: super::context_assembler::PRIVATE_QUESTION_ASSEMBLY_VERSION
                .to_owned(),
            authorization_position: i64::try_from(
                topic_access.authorization_position.max(approval_position),
            )
            .map_err(|_| AiSessionCommandError::Storage)?,
            excluded_count: context.excluded_count,
            excluded_reason: context.excluded_reason,
            facilitation_mode: facilitation_mode.clone(),
        };
        let events = ideapot_domain::ai_session::decide_ask(&fresh_state, command, &admitted)
            .map_err(|_| AiSessionCommandError::Denied)?;
        let recorded = events
            .into_iter()
            .map(|event| {
                if matches!(&event, AiSessionEvent::QuestionAnswered { .. }) {
                    record_with_id(
                        DomainEvent::AiSession(event),
                        principal,
                        session_id,
                        question_event_id,
                        clock,
                        key.key,
                    )
                } else {
                    record(
                        DomainEvent::AiSession(event),
                        principal,
                        session_id,
                        ids,
                        clock,
                        key.key,
                    )
                }
            })
            .collect();
        // The receipt names the output; the answer text is stored once, as
        // the content row written below.
        let result = AnswerReceipt {
            session_id,
            topic_id: view.state.topic_id,
            remaining: fresh_state
                .question_limit
                .saturating_sub(fresh_state.questions_used),
            answer: None,
            output: Some(answer_ref.clone()),
            facilitation_mode,
            cursor: String::new(),
        };
        let result_bytes =
            serde_json::to_vec(&result).map_err(|_| AiSessionCommandError::Storage)?;
        let mut expected_versions = stream_pins(&context_versions);
        expected_versions.push(ExpectedStreamVersion {
            stream_id: session_id,
            version: fresh_version,
        });
        commit
            .commit(CommitBatch {
                topic_guard: Some(topic_guard(result_approval_position, result_fence)),
                expected_versions,
                events: recorded,
                content_writes: vec![
                    ContentWrite {
                        reference: question_ref,
                        body: question,
                    },
                    ContentWrite {
                        reference: answer_ref,
                        body: output,
                    },
                ],
                attachment_writes: vec![],
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key,
                    request_digest: digest,
                    result_bytes,
                },
            })
            .await
            .map_err(map_commit)
    }
    .await
    .map_err(charged)?;
    let receipt = decode_answer_receipt(
        receipt.result_bytes,
        receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
    )
    .map_err(committed)?;
    present_result(reader, workbench, content, owner, command_id, receipt)
        .await
        .map_err(committed)
}

pub async fn record_insight(
    ports: &AiSessionCommandPorts<'_>,
    principal: &Principal,
    request: RecordInsightRequest,
) -> Result<AiSessionResult, AiSessionCommandError> {
    let AiSessionCommandPorts {
        commit,
        reader,
        ids,
        clock,
    } = *ports;
    let RecordInsightRequest {
        session_id,
        command_id,
        body,
    } = request;
    let owner = principal_id(principal)?;
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "RecordInsight".into(),
        scope_marker: session_id.to_string(),
        key: command_id,
    };
    let digest = hash(&[session_id.as_bytes(), body.as_bytes()].concat());
    let _guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    if let Some(receipt) = commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit)?
    {
        return decode_result(
            receipt.result_bytes,
            receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
        );
    }
    if body.trim().is_empty() {
        return Err(AiSessionCommandError::Denied);
    }
    let (state, version) = reader
        .session_facts(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let snapshot = reader
        .topic_access_snapshot(state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let access = super::access::AccessService::<dyn AccessReadPort>::session_decision(
        owner,
        &snapshot,
        state.owner_id,
    );
    if !access.allowed {
        return Err(AiSessionCommandError::NotFound);
    }
    let reference = crate::ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    };
    let events = ideapot_domain::ai_session::decide_record_insight(
        &state,
        ideapot_domain::ai_session::RecordInsight {
            session_id,
            owner_id: owner,
            insight_id: reference.content_id,
            body: reference.clone(),
        },
    )
    .map_err(|_| AiSessionCommandError::Denied)?;
    let result = AiSessionResult {
        session_id,
        topic_id: state.topic_id,
        remaining: state.question_limit.saturating_sub(state.questions_used),
        answer: None,
        facilitation_mode: None,
        cursor: String::new(),
    };
    let receipt = commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: state.topic_id,
                    version: access.topic_version,
                },
                ExpectedStreamVersion {
                    stream_id: session_id,
                    version,
                },
            ],
            events: events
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
                .collect(),
            content_writes: vec![ContentWrite { reference, body }],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: serde_json::to_vec(&result)
                    .map_err(|_| AiSessionCommandError::Storage)?,
            },
        })
        .await
        .map_err(map_commit)?;
    decode_result(
        receipt.result_bytes,
        receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
    )
}

pub async fn compose_summary(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    request: ComposeSummaryRequest<'_>,
) -> Result<AiSessionResult, AiSessionCommandError> {
    compose_summary_with_progress(ports, principal, request, &NoProgress).await
}

/// [`compose_summary`] reporting each stage it enters to `progress`: context
/// assembly once authorization, stale evidence, limit, approval and the
/// selected materials have been judged and before any content is read;
/// model wait once the context is assembled, before the last checks of
/// context and approval that precede the model call; recording once the
/// model has answered. A refusal before authorization, a replayed command
/// and a failure end the stages where they occur.
pub async fn compose_summary_with_progress(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    request: ComposeSummaryRequest<'_>,
    progress: &dyn JobProgress,
) -> Result<AiSessionResult, AiSessionCommandError> {
    let AiSessionModelPorts {
        commit,
        reader,
        workbench,
        content,
        ids,
        clock,
        ..
    } = *ports;
    let ComposeSummaryRequest {
        session_id,
        command_id,
        mut turn_ids,
        mut material_ids,
        model_id,
        input_budget,
    } = request;
    let owner = principal_id(principal)?;
    turn_ids.sort();
    turn_ids.dedup();
    material_ids.sort();
    material_ids.dedup();
    let digest = hash(
        &serde_json::to_vec(&(session_id, &turn_ids, &material_ids))
            .map_err(|_| AiSessionCommandError::Storage)?,
    );
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "ComposeSummary".into(),
        scope_marker: session_id.to_string(),
        key: command_id,
    };
    let _guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    if let Some(receipt) = commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit)?
    {
        let receipt = decode_answer_receipt(
            receipt.result_bytes,
            receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
        )?;
        return present_result(reader, workbench, content, owner, command_id, receipt).await;
    }
    if turn_ids.is_empty() {
        return Err(AiSessionCommandError::Denied);
    }
    let budget = input_budget
        .filter(|v| *v > 0)
        .ok_or(AiSessionCommandError::Denied)?;
    let (state, _) = reader
        .session_facts(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let snapshot = workbench
        .workbench_snapshot(state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let access = super::access::AccessService::<dyn AccessReadPort>::session_decision(
        owner,
        &snapshot.access,
        state.owner_id,
    );
    if !access.allowed {
        return Err(AiSessionCommandError::NotFound);
    }
    let admission_key = admission_key(&key);
    ensure_not_admitted(commit, &admission_key, digest).await?;
    let view = reader
        .session_content(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let impact = super::ai_impact::AiImpact::evaluate(owner, &snapshot, &view);
    if turn_ids.iter().any(|id| impact.is_stale(*id)) {
        return Err(AiSessionCommandError::Invalid(
            "Evidence changed — regenerate before use".into(),
        ));
    }
    // An earlier answer that rests on a connector material is never sent
    // again, even as a selected turn.
    if turn_ids.iter().any(|id| impact.is_connector_derived(*id)) {
        return Err(AiSessionCommandError::Invalid(
            super::context_assembler::SOURCE_NOT_SENT.into(),
        ));
    }
    let deletion_roots =
        super::ai_impact::AiImpact::provenance_roots(owner, &snapshot, &view, &turn_ids);
    let mut guard_materials = material_ids.clone();
    guard_materials.extend(impact.material_dependencies_for(&turn_ids));
    guard_materials.sort_unstable();
    guard_materials.dedup();
    let context_versions = super::context_assembler::ContextAssembler::context_stream_versions(
        &snapshot,
        owner,
        &guard_materials,
    );
    if view.state.questions_used >= view.state.question_limit
        || (view.state.exhausted && !view.state.resumed)
    {
        return Err(AiSessionCommandError::BudgetExhausted);
    }
    let (approval, approval_position) = reader
        .current_data_processing(state.topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Denied)?;
    if !approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, state.topic_id) {
        return Err(AiSessionCommandError::Denied);
    }
    let fold = super::workbench::Fold::from_snapshot(&snapshot);
    let mut materials = Vec::new();
    for id in &material_ids {
        let material = fold
            .materials
            .get(id)
            .ok_or(AiSessionCommandError::NotFound)?;
        if !super::access::AccessService::<dyn AccessReadPort>::material_visible(
            owner,
            &snapshot,
            &material.registration,
        ) || !approval.permits(
            MODEL_PROVIDER,
            model_id,
            MODEL_PURPOSE,
            material.registration.topic_id,
        ) {
            return Err(AiSessionCommandError::NotFound);
        }
        // One exclusion judgment covers extraction, material availability and
        // online material, which is never sent to the model.
        if material.ai_excluded() {
            return Err(AiSessionCommandError::Denied);
        }
        materials.push(material);
    }
    progress
        .entered(
            JobKindWire::ShareSummary,
            ProgressStageWire::ContextAssembly,
        )
        .await;
    let topic = reader
        .topic_content(state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let mut fixed = vec![topic.title.clone(), topic.purpose.clone()];
    let mut fixed_text = String::new();
    let mut turns = Vec::new();
    for id in turn_ids {
        let turn = view
            .turns
            .iter()
            .find(|turn| turn.answer_ref.content_id == id)
            .ok_or(AiSessionCommandError::NotFound)?;
        fixed_text.push_str(&format!(
            "\nQuestion: {}\nAnswer: {}\n",
            turn.question, turn.answer
        ));
        fixed.extend([turn.question_ref.clone(), turn.answer_ref.clone()]);
        turns.push(turn.answer_ref.clone());
    }
    let mut citations = Vec::new();
    for material in &materials {
        let title = content
            .get(&material.registration.title)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        let body = content
            .get(&material.body)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        fixed_text.push_str(&format!("\nMaterial: {title}\n{body}\n"));
        fixed.extend([material.registration.title.clone(), material.body.clone()]);
        citations.push(crate::MaterialCitation {
            material_id: material.registration.material_id,
            version: material.version,
        });
    }
    let mut perspectives = Vec::new();
    // A record whose citation lineage rests on an original whose deletion was
    // requested is withheld like a connector-derived one (8.36 exclusion),
    // before any of its bodies is read. Selected turns and materials above
    // are the user's own inputs and keep their refusals.
    let carried = super::context_assembler::ContextAssembler::perspectives_unrequested(
        &snapshot, owner, &fold,
    );
    let withheld = carried.markers();
    for record in carried.records {
        let evidence = super::access::AccessService::<dyn AccessReadPort>::filter_evidence_snapshot(
            owner,
            record.candidates.clone(),
            std::slice::from_ref(&snapshot.access),
        );
        if evidence.allowed.len() != record.candidates.len() {
            continue;
        }
        let mut bodies = Vec::new();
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
    let title = content
        .get(&topic.title)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Storage)?;
    let purpose = content
        .get(&topic.purpose)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Storage)?;
    let context = super::context_assembler::ContextAssembler::share_summary(
        super::context_assembler::ShareSummaryInput {
            title: &title,
            purpose: &purpose,
            fixed_text: &fixed_text,
            fixed,
            perspectives,
            withheld,
            input_budget: budget,
        },
    );
    // Report the model wait before the last checks, never between them and
    // the provider call (see `ask_question_with_progress`).
    progress
        .entered(JobKindWire::ShareSummary, ProgressStageWire::ModelWait)
        .await;
    let refresh = workbench
        .workbench_snapshot(state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Conflict)?;
    // The requester must still have the session before anything reaches the
    // model, as for a question (a lost membership is a conflict).
    if super::context_assembler::ContextAssembler::context_stream_versions(
        &refresh,
        owner,
        &guard_materials,
    ) != context_versions
        || !super::access::AccessService::<dyn AccessReadPort>::session_decision(
            owner,
            &refresh.access,
            state.owner_id,
        )
        .allowed
    {
        return Err(AiSessionCommandError::Conflict);
    }
    // An answer whose original was asked to be deleted while the context was
    // read never reaches the model, whoever may read that original.
    {
        let refresh_impact = super::ai_impact::AiImpact::evaluate(owner, &refresh, &view);
        if turns
            .iter()
            .any(|turn| refresh_impact.withholds(turn.content_id))
        {
            return Err(AiSessionCommandError::Conflict);
        }
    }
    let admission_fence = refresh.access.authorization_position;
    // Re-adjudicate the processing approval immediately before the provider
    // call; the earlier read must not authorize a transmission that starts
    // after a revocation landed during content reads.
    let (refreshed_approval, refreshed_approval_position) = reader
        .current_data_processing(state.topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Denied)?;
    if !refreshed_approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, state.topic_id) {
        return Err(AiSessionCommandError::Denied);
    }
    let approval_position = approval_position.max(refreshed_approval_position);
    let (admitted, mut answer) = call_model(
        ports,
        principal,
        ModelCallSlot {
            key: &admission_key,
            request_digest: digest,
            state: &view.state,
            session_version: view.version,
            kind: ModelCallKind::ShareSummary,
            run_id: None,
            guard: crate::TopicSnapshotGuard::approval_only(
                state.topic_id,
                MODEL_PROVIDER,
                MODEL_PURPOSE,
                approval_position,
            )
            .with_deletion_roots(admission_fence, deletion_roots.clone()),
            expected_versions: stream_pins(&context_versions),
            before_admission: Vec::new(),
        },
        ModelRequest {
            model_id: model_id.to_owned(),
            instructions: context.instructions,
            data: context.data,
            purpose: "share-summary".into(),
            topic_id: state.topic_id,
        },
    )
    .await?;
    let receipt = async {
        progress
            .entered(JobKindWire::ShareSummary, ProgressStageWire::Recording)
            .await;
        let refreshed = workbench
            .workbench_snapshot(state.topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Conflict)?;
        if super::context_assembler::ContextAssembler::context_stream_versions(
            &refreshed,
            owner,
            &guard_materials,
        ) != context_versions
            || !super::access::AccessService::<dyn AccessReadPort>::session_decision(
                owner,
                &refreshed.access,
                state.owner_id,
            )
            .allowed
            || materials.iter().any(|material| {
                !super::access::AccessService::<dyn AccessReadPort>::material_visible(
                    owner,
                    &refreshed,
                    &material.registration,
                )
            })
            || {
                let refreshed_fold = super::workbench::Fold::from_snapshot(&refreshed);
                materials.iter().any(|material| {
                    refreshed_fold
                        .materials
                        .get(&material.registration.material_id)
                        .is_none_or(|refs| refs.text_blocked())
                })
            }
            // A request that arrived while the model ran wins over an answer
            // it was selected to carry, whoever may read the original.
            || {
                let refreshed_impact = super::ai_impact::AiImpact::evaluate(owner, &refreshed, &view);
                turns.iter().any(|turn| refreshed_impact.withholds(turn.content_id))
            }
        {
            return Err(AiSessionCommandError::Conflict);
        }
        let result_fence = refreshed.access.authorization_position;
        if answer.evidence.is_empty() && answer.hypotheses.is_empty() && answer.unknowns.is_empty()
        {
            return Err(AiSessionCommandError::InvalidModelResponse);
        }
        answer.partial_perspective = context.partial_perspective;
        answer.inaccessible_evidence_count = context.excluded_count;
        answer.stale.clear();
        answer.coverage.clear();
        answer.key_questions.clear();
        answer.clarification = None;
        answer.claim_draft = None;
        answer.automatic_question = None;
        answer.automatic_review = None;
        answer.automatic_context_check = None;
        answer.expert_suggestion = None;
        let (fresh_state, fresh_version) = reader
            .session_facts(session_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        if fresh_version != view.version + 1 + u64::from(admitted.used == view.state.question_limit)
        {
            return Err(AiSessionCommandError::Conflict);
        }
        let (final_approval, final_position) = reader
            .current_data_processing(state.topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Denied)?;
        if !final_approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, state.topic_id) {
            return Err(AiSessionCommandError::Denied);
        }
        let result_approval_position = approval_position.max(final_position);
        let output = crate::ContentRef {
            content_id: ids.next_uuid(),
            version: 1,
        };
        let events = ideapot_domain::ai_session::decide_compose_summary(
            &fresh_state,
            ideapot_domain::ai_session::ComposeSummary {
                session_id,
                owner_id: owner,
                summary_id: output.content_id,
                turns,
                materials: citations,
                generation: AskQuestion {
                    session_id,
                    owner_id: owner,
                    question: output.clone(),
                    answer: output.clone(),
                    used_content: context.used_content,
                    used_event_ids: context.used_event_ids,
                    model_id: model_id.into(),
                    assembly_version: super::context_assembler::SHARE_SUMMARY_ASSEMBLY_VERSION
                        .into(),
                    authorization_position: i64::try_from(
                        access.authorization_position.max(approval_position),
                    )
                    .map_err(|_| AiSessionCommandError::Storage)?,
                    excluded_count: context.excluded_count,
                    excluded_reason: context.excluded_reason,
                    facilitation_mode: None,
                },
            },
            &admitted,
        )
        .map_err(|_| AiSessionCommandError::Denied)?;
        let mut expected_versions = stream_pins(&context_versions);
        expected_versions.push(ExpectedStreamVersion {
            stream_id: session_id,
            version: fresh_version,
        });
        // The receipt names the output; the summary text is stored once, as
        // the content row written below.
        let result = AnswerReceipt {
            session_id,
            topic_id: state.topic_id,
            remaining: fresh_state
                .question_limit
                .saturating_sub(fresh_state.questions_used),
            answer: None,
            output: Some(output.clone()),
            facilitation_mode: None,
            cursor: String::new(),
        };
        commit
            .commit(CommitBatch {
                topic_guard: Some(
                    crate::TopicSnapshotGuard::approval_only(
                        state.topic_id,
                        MODEL_PROVIDER,
                        MODEL_PURPOSE,
                        result_approval_position,
                    )
                    .with_deletion_roots(result_fence, deletion_roots),
                ),
                expected_versions,
                events: events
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
                    .collect(),
                content_writes: vec![ContentWrite {
                    reference: output,
                    body: serde_json::to_string(&answer)
                        .map_err(|_| AiSessionCommandError::Storage)?,
                }],
                attachment_writes: vec![],
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key,
                    request_digest: digest,
                    result_bytes: serde_json::to_vec(&result)
                        .map_err(|_| AiSessionCommandError::Storage)?,
                },
            })
            .await
            .map_err(map_commit)
    }
    .await
    .map_err(charged)?;
    let receipt = decode_answer_receipt(
        receipt.result_bytes,
        receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
    )
    .map_err(committed)?;
    present_result(reader, workbench, content, owner, command_id, receipt)
        .await
        .map_err(committed)
}

/// The result of a command whose commit succeeded: a failed read-back cannot
/// undo it, so a transient storage failure is an interrupted call. A closed
/// access decision (`NotFound`) and every policy refusal stay as they are.
fn committed(error: AiSessionCommandError) -> AiSessionCommandError {
    match error {
        AiSessionCommandError::Storage => AiSessionCommandError::CallInterrupted,
        other => other,
    }
}

pub async fn raise_question_limit(
    ports: &AiSessionCommandPorts<'_>,
    principal: &Principal,
    request: RaiseQuestionLimitRequest,
) -> Result<(), AiSessionCommandError> {
    let AiSessionCommandPorts {
        commit,
        reader,
        ids,
        clock,
    } = *ports;
    let RaiseQuestionLimitRequest {
        session_id,
        new_limit,
        command_id,
    } = request;
    let operator = principal_id(principal)?;
    let key = IdempotencyKey {
        principal_id: operator,
        command_type: "RaiseQuestionLimit".into(),
        scope_marker: session_id.to_string(),
        key: command_id,
    };
    let digest = hash(&[session_id.as_bytes(), new_limit.to_be_bytes().as_slice()].concat());
    if commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit)?
        .is_some()
    {
        return Ok(());
    }
    let (state, version) = reader
        .session_facts(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let command = RaiseQuestionLimit {
        session_id,
        new_limit,
    };
    let event = ideapot_domain::ai_session::decide_raise_limit(&state, command)
        .map_err(|_| AiSessionCommandError::Denied)?
        .into_iter()
        .next()
        .ok_or(AiSessionCommandError::Storage)?;
    commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: session_id,
                version,
            }],
            events: vec![record(
                DomainEvent::AiSession(event),
                principal,
                session_id,
                ids,
                clock,
                key.key,
            )],
            content_writes: vec![],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: Vec::new(),
            },
        })
        .await
        .map_err(map_commit)?;
    Ok(())
}

pub async fn resume_ai_session(
    commit: &dyn CommitPort,
    reader: &dyn AiSessionReadPort,
    ids: &dyn IdPort,
    clock: &dyn ClockPort,
    principal: &Principal,
    session_id: Uuid,
    command_id: Uuid,
) -> Result<(), AiSessionCommandError> {
    let owner = principal_id(principal)?;
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "ResumeAiSession".into(),
        scope_marker: session_id.to_string(),
        key: command_id,
    };
    let digest = hash(session_id.as_bytes());
    if commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit)?
        .is_some()
    {
        return Ok(());
    }
    let (session_state, _) = reader
        .session_facts(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let topic_snapshot = reader
        .topic_access_snapshot(session_state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if !super::access::AccessService::<dyn AccessReadPort>::session_decision(
        owner,
        &topic_snapshot,
        session_state.owner_id,
    )
    .allowed
    {
        return Err(AiSessionCommandError::NotFound);
    }
    let view = reader
        .session_content(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let command = ResumeAiSession {
        session_id,
        owner_id: owner,
    };
    let event = ideapot_domain::ai_session::decide_resume(&view.state, command)
        .map_err(|_| AiSessionCommandError::BudgetExhausted)?
        .into_iter()
        .next()
        .ok_or(AiSessionCommandError::Storage)?;
    commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: view.state.topic_id,
                    version: topic_snapshot.facts.version,
                },
                ExpectedStreamVersion {
                    stream_id: session_id,
                    version: view.version,
                },
            ],
            events: vec![record(
                DomainEvent::AiSession(event),
                principal,
                session_id,
                ids,
                clock,
                key.key,
            )],
            content_writes: vec![],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: Vec::new(),
            },
        })
        .await
        .map_err(map_commit)?;
    Ok(())
}

pub(super) fn record(
    event: DomainEvent,
    principal: &Principal,
    stream_id: Uuid,
    ids: &dyn IdPort,
    clock: &dyn ClockPort,
    command_id: Uuid,
) -> RecordedDomainEvent {
    record_with_id(
        event,
        principal,
        stream_id,
        ids.next_event_id(),
        clock,
        command_id,
    )
}
pub(super) fn record_with_id(
    event: DomainEvent,
    principal: &Principal,
    stream_id: Uuid,
    event_id: EventId,
    clock: &dyn ClockPort,
    command_id: Uuid,
) -> RecordedDomainEvent {
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id,
            causation_id: command_id,
            correlation_id: command_id,
            actor: principal.actor.clone(),
            recorded_at: clock.now_micros(),
            stream_id,
            payload: canonicalize(&event),
        },
        event,
    }
}
pub(super) fn principal_id(principal: &Principal) -> Result<Uuid, AiSessionCommandError> {
    principal
        .actor
        .id
        .parse()
        .map_err(|_| AiSessionCommandError::Unauthenticated)
}
pub(super) fn hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}
/// The admission key of a root command: same principal, scope and client id
/// under a distinct command type, so root replay and admission never collide.
fn admission_key(key: &IdempotencyKey) -> IdempotencyKey {
    IdempotencyKey {
        command_type: format!("{}ModelCall", key.command_type),
        ..key.clone()
    }
}
fn stream_pins(versions: &std::collections::BTreeMap<Uuid, u64>) -> Vec<ExpectedStreamVersion> {
    versions
        .iter()
        .map(|(stream_id, version)| ExpectedStreamVersion {
            stream_id: *stream_id,
            version: *version,
        })
        .collect()
}
pub(super) fn map_commit(error: PortError) -> AiSessionCommandError {
    match error {
        PortError::Conflict => AiSessionCommandError::Conflict,
        PortError::NotFound => AiSessionCommandError::NotFound,
        PortError::Denied => AiSessionCommandError::Denied,
        PortError::Unavailable(_) => AiSessionCommandError::Storage,
    }
}
pub(super) fn decode_result(
    bytes: Vec<u8>,
    cursor: String,
) -> Result<AiSessionResult, AiSessionCommandError> {
    let mut result: AiSessionResult =
        serde_json::from_slice(&bytes).map_err(|_| AiSessionCommandError::Storage)?;
    result.cursor = cursor;
    Ok(result)
}

/// Decodes the receipt of a private question or a share summary; the cursor
/// is the one the commit returned for it.
fn decode_answer_receipt(
    bytes: Vec<u8>,
    cursor: String,
) -> Result<AnswerReceipt, AiSessionCommandError> {
    let mut receipt: AnswerReceipt =
        serde_json::from_slice(&bytes).map_err(|_| AiSessionCommandError::Storage)?;
    receipt.cursor = cursor;
    Ok(receipt)
}

/// Receipts are immutable, but authorization and freshness are not. Replays
/// never invoke inference, and identical answer bodies from different commands
/// are distinguished by the recorded EvidenceUsed envelope's causation id.
///
/// A receipt names the output it committed and the answer is read from the
/// content store with the reader's current rights: an output made from an
/// original whose deletion was requested is withheld without reading its
/// body. A receipt of an earlier release holds the answer inline and is
/// presented as it always was.
async fn present_result(
    reader: &dyn AiSessionReadPort,
    workbench: &dyn crate::WorkbenchReadPort,
    content: &dyn ContentStorePort,
    viewer: Uuid,
    command_id: Uuid,
    receipt: AnswerReceipt,
) -> Result<AiSessionResult, AiSessionCommandError> {
    let AnswerReceipt {
        session_id,
        topic_id,
        remaining,
        answer,
        output,
        facilitation_mode,
        cursor,
    } = receipt;
    let mut result = AiSessionResult {
        session_id,
        topic_id,
        remaining,
        answer,
        facilitation_mode,
        cursor,
    };
    let (state, _) = reader
        .session_facts(result.session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let access = reader
        .topic_access_snapshot(state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if !super::access::AccessService::<dyn AccessReadPort>::session_decision(
        viewer,
        &access,
        state.owner_id,
    )
    .allowed
    {
        return Err(AiSessionCommandError::NotFound);
    }
    let view = reader
        .session_content(result.session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let snapshot = workbench
        .workbench_snapshot(state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if !super::access::AccessService::<dyn AccessReadPort>::session_decision(
        viewer,
        &snapshot.access,
        state.owner_id,
    )
    .allowed
    {
        return Err(AiSessionCommandError::NotFound);
    }
    let provenance = view
        .turns
        .iter()
        .filter_map(|turn| turn.provenance.as_ref())
        .chain(
            view.summaries
                .iter()
                .filter_map(|summary| summary.provenance.as_ref()),
        )
        .find(|provenance| provenance.command_id == command_id);
    if let Some(output) = output {
        let impact =
            super::ai_impact::AiImpact::evaluate_for_reader(viewer, &snapshot, &view, workbench)
                .await
                .map_err(map_commit)?;
        let mut answer = if impact.withholds(output.content_id) {
            ModelAnswer::withheld()
        } else {
            let body = content
                .get(&output)
                .await
                .map_err(map_commit)?
                .ok_or(AiSessionCommandError::Storage)?;
            serde_json::from_str(&body).map_err(|_| AiSessionCommandError::Storage)?
        };
        impact.present(output.content_id, &mut answer);
        result.answer = Some(answer);
        return Ok(result);
    }
    if let Some(answer) = &mut result.answer {
        match provenance {
            Some(provenance) => {
                super::ai_impact::AiImpact::evaluate_for_reader(viewer, &snapshot, &view, workbench)
                    .await
                    .map_err(map_commit)?
                    .present(provenance.output_id.content_id, answer)
            }
            None => answer.stale = Vec::new(),
        }
    }
    Ok(result)
}

/// A replayed receipt of a breadth and depth check, a wording clarification
/// or a claim draft carries the stored answer. Whoever judged the requester,
/// the answer of an output made from an original whose deletion was requested
/// is withheld here too.
pub(super) async fn withhold_replay(
    reader: &dyn AiSessionReadPort,
    workbench: &dyn crate::WorkbenchReadPort,
    viewer: Uuid,
    command_id: Uuid,
    mut result: AiSessionResult,
) -> Result<AiSessionResult, AiSessionCommandError> {
    if result.answer.is_none() {
        return Ok(result);
    }
    let view = reader
        .session_content(result.session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let snapshot = workbench
        .workbench_snapshot(result.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let provenance = view
        .turns
        .iter()
        .chain(&view.breadth_depth_checks)
        .chain(&view.wording_clarifications)
        .chain(&view.claim_drafts)
        .filter_map(|turn| turn.provenance.as_ref())
        .find(|provenance| provenance.command_id == command_id);
    if let Some(provenance) = provenance {
        let impact =
            super::ai_impact::AiImpact::evaluate_for_reader(viewer, &snapshot, &view, workbench)
                .await
                .map_err(map_commit)?;
        let output_id = provenance.output_id.content_id;
        if impact.withholds(output_id) {
            let mut withheld = ModelAnswer::withheld();
            withheld.stale = impact.shown_stale(output_id);
            result.answer = Some(withheld);
        }
    }
    Ok(result)
}

fn existing_session_result(view: crate::AiSessionView, topic_id: Uuid) -> AiSessionResult {
    AiSessionResult {
        session_id: view.state.session_id,
        topic_id,
        remaining: view
            .state
            .question_limit
            .saturating_sub(view.state.questions_used),
        answer: None,
        facilitation_mode: None,
        cursor: String::new(),
    }
}
