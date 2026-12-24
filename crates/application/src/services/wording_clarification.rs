// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The private AI wording clarification: a session command that suggests
//! clearer official wording for the current decision wording version. It
//! follows the private-question path step for step, records only existing
//! events and is split off the Q&A turns on read, so only its owner sees it.
//! Adopting a suggestion only fills the wording refinement editor.

use super::ai_session::{
    decode_result, map_commit, principal_id, record, record_with_id, AiSessionCommandError,
    AiSessionModelPorts, AiSessionResult,
};
use super::context_assembler::{
    missing_perspective_counts, ClarificationPremise, ContextAssembler, WordingClarificationInput,
    WORDING_CLARIFICATION_ASSEMBLY_VERSION,
};
use super::data_processing::{MODEL_PROVIDER, MODEL_PURPOSE};
use super::model_admission::{call_model, charged, ModelCallSlot};
use crate::{
    ports::{
        AccessReadPort, CommitBatch, ContentWrite, ExpectedStreamVersion, IdempotencyKey,
        IdempotencyRecord, JobProgress, ModelRequest, NoProgress, TopicSnapshotGuard,
    },
    ActorKind, AiSessionView, AskQuestion, ContentRef, DataProcessingApprovalSet, DomainEvent,
    EventId, EvidenceCandidate, MeaningChangePoint, MissingPerspective, ModelAnswer,
    PartialPerspective, Principal, Uuid, WordingClarificationOutput, WordingClarificationProposal,
    WordingClarificationRequest, WorkbenchSnapshot, WORDING_CLARIFICATION_PURPOSE,
};
use ideapot_domain::agreement::{self, decision_stream_id, DecisionState, DecisionVersion};
use ideapot_domain::ai_session::{budget_block, BudgetBlock, ModelCallKind};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{AiStaleReasonWire, JobKindWire, PerspectiveOmissionsWire, ProgressStageWire};

/// Longest suggested wording, conditions or uncertainty, in characters.
const MAX_FIELD_CHARS: usize = 4000;
/// Most points where meaning or conditions may change.
const MAX_CHANGE_POINTS: usize = 8;

/// One wording clarification: the session, the command id, the topic and
/// wording versions the requester saw, and the model settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestWordingClarificationRequest<'a> {
    pub session_id: Uuid,
    pub command_id: Uuid,
    pub topic_version: u64,
    pub wording_version: u64,
    pub model_id: &'a str,
    pub input_budget: Option<u32>,
    /// The screen language, read when the command first runs; never part of
    /// the command's digest.
    pub answer_language: crate::AnswerLanguage,
}

fn request_digest(session_id: Uuid, topic_version: u64, wording_version: u64) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(b"wording-clarification-v1");
    digest.update(session_id.as_bytes());
    digest.update(topic_version.to_be_bytes());
    digest.update(wording_version.to_be_bytes());
    digest.finalize().into()
}

/// The current decision wording version folded from one snapshot, and the
/// event that recorded it.
fn current_wording(
    snapshot: &WorkbenchSnapshot,
) -> Result<Option<(DecisionVersion, EventId)>, AiSessionCommandError> {
    let mut state = DecisionState::default();
    for recorded in &snapshot.events {
        agreement::evolve(&mut state, &recorded.event);
    }
    let Some(current) = state.current else {
        return Ok(None);
    };
    let event_id = snapshot
        .events
        .iter()
        .rev()
        .find_map(|recorded| {
            let version = match &recorded.event {
                DomainEvent::DecisionProposed(_) => 1,
                DomainEvent::DecisionRevised(event) => event.wording_version,
                _ => return None,
            };
            (version == current.wording_version).then_some(recorded.header.event_id)
        })
        .ok_or(AiSessionCommandError::Storage)?;
    Ok(Some((current, event_id)))
}

/// Refuses a request whose premises, or any claim they depend on, rest on a
/// connector material: the lineage follows the recorded dependencies, so it
/// is judged on every snapshot the request reads rather than by stream
/// versions of the premises alone.
fn premises_sendable(
    snapshot: &WorkbenchSnapshot,
    fold: &super::workbench::Fold,
    premises: &[Uuid],
) -> Result<(), AiSessionCommandError> {
    let lineage = super::connector_lineage::ConnectorLineage::of(snapshot, fold);
    if premises
        .iter()
        .any(|premise| lineage.contains_claim(*premise))
    {
        return Err(AiSessionCommandError::Invalid(
            ideapot_wire::MessageCodeWire::SourceNotSent,
        ));
    }
    Ok(())
}

/// The streams a clarification judged: the topic (context version), the
/// decision (wording version) and each premise claim (state, condition,
/// citations). Sorted by stream id. Every one is a record the requester sees.
fn clarification_stream_versions(
    snapshot: &WorkbenchSnapshot,
    fold: &super::workbench::Fold,
    topic_id: Uuid,
    premises: &[Uuid],
) -> Vec<(Uuid, u64)> {
    let version = |stream: &Uuid| fold.versions.get(stream).copied().unwrap_or_default();
    let decision = decision_stream_id(topic_id);
    let mut versions = vec![
        (topic_id, snapshot.access.facts.version),
        (decision, version(&decision)),
    ];
    versions.extend(premises.iter().map(|claim| (*claim, version(claim))));
    versions.sort_unstable();
    versions.dedup();
    versions
}

/// Stored multi-line text: `\r\n` and a lone `\r` become `\n`, tabs become
/// spaces, then the text is trimmed. `None` when any other control character
/// remains.
fn field_text(text: &str) -> Option<String> {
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
    Some(normalized.trim().to_owned())
}

/// Validates and normalizes the model's suggestion against the stored wording,
/// conditions and uncertainty. Returns whether the suggestion is unchanged;
/// any failure is `InvalidModelResponse`, so nothing is written or debited.
pub(crate) fn normalize_clarification(
    proposal: Option<WordingClarificationProposal>,
    current: [&str; 3],
) -> Result<(WordingClarificationProposal, bool), AiSessionCommandError> {
    const INVALID: AiSessionCommandError = AiSessionCommandError::InvalidModelResponse;
    let proposal = proposal.ok_or(INVALID)?;
    let field = |text: &str, required: bool| {
        field_text(text).filter(|text| {
            let length = text.chars().count();
            length <= MAX_FIELD_CHARS && (!required || length > 0)
        })
    };
    let wording = field(&proposal.wording, true).ok_or(INVALID)?;
    let conditions = field(&proposal.conditions, false).ok_or(INVALID)?;
    let uncertainty = field(&proposal.uncertainty, false).ok_or(INVALID)?;
    if proposal.change_points.len() > MAX_CHANGE_POINTS {
        return Err(INVALID);
    }
    let mut change_points = Vec::with_capacity(proposal.change_points.len());
    for point in proposal.change_points {
        change_points.push(MeaningChangePoint {
            field: point.field,
            point: super::proposal_text(&point.point).ok_or(INVALID)?,
        });
    }
    let stored = |text: &str| field_text(text).unwrap_or_else(|| text.trim().to_owned());
    let unchanged = wording == stored(current[0])
        && conditions == stored(current[1])
        && uncertainty == stored(current[2]);
    if unchanged {
        change_points.clear();
    } else if change_points.is_empty() {
        // Any difference may change meaning or conditions, so a changed
        // suggestion must name where.
        return Err(INVALID);
    }
    Ok((
        WordingClarificationProposal {
            wording,
            conditions,
            uncertainty,
            change_points,
        },
        unchanged,
    ))
}

/// Runs the owner's wording clarification. The person check precedes every
/// read; ownership, topic access and related membership are judged before
/// an idempotent replay is served; budget, processing approval and the atomic
/// commit mirror `ask_question`.
pub async fn suggest_wording_clarification(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    request: SuggestWordingClarificationRequest<'_>,
) -> Result<AiSessionResult, AiSessionCommandError> {
    suggest_wording_clarification_with_progress(ports, principal, request, &NoProgress).await
}

/// [`suggest_wording_clarification`] reporting each stage it enters to
/// `progress`: context assembly once the person, wording, authorization,
/// related membership, limit, approval and the requested versions have
/// passed; model wait once the context is assembled, before the last checks
/// of access, membership, context and approval that precede the model call;
/// recording once the model has answered. A refusal before authorization, a
/// replayed command and a failure end the stages where they occur.
pub async fn suggest_wording_clarification_with_progress(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    request: SuggestWordingClarificationRequest<'_>,
    progress: &dyn JobProgress,
) -> Result<AiSessionResult, AiSessionCommandError> {
    let AiSessionModelPorts {
        commit,
        reader,
        workbench,
        content,
        model: _,
        ids,
        clock,
    } = *ports;
    let SuggestWordingClarificationRequest {
        session_id,
        command_id,
        topic_version,
        wording_version,
        model_id,
        input_budget,
        answer_language,
    } = request;
    let owner = principal_id(principal)?;
    if principal.actor.kind != ActorKind::Human {
        return Err(AiSessionCommandError::Invalid(
            ideapot_wire::MessageCodeWire::PersonRequired,
        ));
    }
    if wording_version == 0 {
        return Err(AiSessionCommandError::Invalid(
            ideapot_wire::MessageCodeWire::NoWording,
        ));
    }
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "WordingClarification".into(),
        scope_marker: session_id.to_string(),
        key: command_id,
    };
    let digest = request_digest(session_id, topic_version, wording_version);
    let admission_key = IdempotencyKey {
        command_type: "WordingClarificationModelCall".into(),
        ..key.clone()
    };
    // Held across lookup, provider I/O and the atomic commit so only one
    // concurrent request can invoke the model.
    let _command_guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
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
    if !topic_snapshot.facts.related.contains(&owner) {
        return Err(AiSessionCommandError::Invalid(
            ideapot_wire::MessageCodeWire::NotRelated,
        ));
    }
    // A replay is served only after the requester was judged above.
    if let Some(receipt) = commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit)?
    {
        let replayed = decode_result(
            receipt.result_bytes,
            receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
        )?;
        return super::ai_session::withhold_replay(reader, workbench, owner, command_id, replayed)
            .await;
    }
    super::model_admission::ensure_not_admitted(commit, &admission_key, digest).await?;
    let input_budget = input_budget
        .filter(|budget| *budget > 0)
        .ok_or(AiSessionCommandError::Denied)?;
    let view: AiSessionView = reader
        .session_content(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if budget_block(&view.state) == Some(BudgetBlock::QuestionLimit) {
        return Err(AiSessionCommandError::BudgetExhausted);
    }
    let topic_id = view.state.topic_id;
    let (approval, approval_position): (DataProcessingApprovalSet, crate::LedgerPosition) = reader
        .current_data_processing(topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Denied)?;
    if !approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, topic_id) {
        return Err(AiSessionCommandError::Denied);
    }
    if budget_block(&view.state) == Some(BudgetBlock::SessionPaused) {
        return Err(AiSessionCommandError::BudgetExhausted);
    }
    let s1 = workbench
        .workbench_snapshot(topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if s1.access.facts.version != topic_snapshot.facts.version
        || s1.access.facts.version != topic_version
    {
        return Err(AiSessionCommandError::Conflict);
    }
    let (decision, decision_event) = current_wording(&s1)?.ok_or(
        AiSessionCommandError::Invalid(ideapot_wire::MessageCodeWire::NoWording),
    )?;
    if decision.wording_version != wording_version {
        return Err(AiSessionCommandError::Conflict);
    }
    // A premise that rests on a connector material would put its claim body
    // in the prompt, and a clarified wording may rewrite any premise, so the
    // whole request is refused rather than sent in part.
    let fold = super::workbench::Fold::from_snapshot(&s1);
    premises_sendable(&s1, &fold, &decision.premises)?;
    progress
        .entered(
            JobKindWire::WordingClarification,
            ProgressStageWire::ContextAssembly,
        )
        .await;

    // Inputs from s1 only, as the requester may read them (AD-8): the stored
    // wording version and the claims a person linked to it as premises.
    let decision_refs: Vec<ContentRef> = std::iter::once(decision.wording.clone())
        .chain(decision.conditions.clone())
        .chain(decision.uncertainty.clone())
        .collect();
    let mut evidence_candidates: Vec<EvidenceCandidate> = decision_refs
        .iter()
        .map(|reference| EvidenceCandidate {
            reference: reference.clone(),
            topic_id,
            private_owner: None,
            shared_recipients: Default::default(),
            event_id: Some(decision_event),
        })
        .collect();
    let mut premise_refs = Vec::with_capacity(decision.premises.len());
    for claim_id in &decision.premises {
        let claim = fold
            .claims
            .get(claim_id)
            .ok_or(AiSessionCommandError::Storage)?;
        let event_id = super::context_assembler::current_claim_event(&s1, *claim_id)
            .ok_or(AiSessionCommandError::Storage)?;
        for reference in std::iter::once(&claim.current.body).chain(&claim.current.condition) {
            evidence_candidates.push(EvidenceCandidate {
                reference: reference.clone(),
                topic_id,
                private_owner: None,
                shared_recipients: Default::default(),
                event_id: Some(event_id),
            });
        }
        premise_refs.push((
            super::workbench::state_label(claim.current.state),
            claim.current.body.clone(),
            claim.current.condition.clone(),
            event_id,
        ));
    }
    let candidates = evidence_candidates.clone();
    let evidence = super::access::AccessService::<dyn AccessReadPort>::filter_evidence_snapshot(
        owner,
        evidence_candidates,
        std::slice::from_ref(&topic_snapshot),
    );
    // Member-visible records; unreachable defence like the 4.8 reasons.
    if candidates
        .iter()
        .any(|candidate| !evidence.allowed.contains(candidate))
    {
        return Err(AiSessionCommandError::Conflict);
    }
    let read = |reference: ContentRef| async move {
        content
            .get(&reference)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Storage)
    };
    let wording_text = read(decision.wording.clone()).await?;
    let conditions_text = match &decision.conditions {
        Some(reference) => read(reference.clone()).await?,
        None => String::new(),
    };
    let uncertainty_text = match &decision.uncertainty {
        Some(reference) => read(reference.clone()).await?,
        None => String::new(),
    };
    let mut premise_texts = Vec::with_capacity(premise_refs.len());
    for (_, claim_ref, condition_ref, _) in &premise_refs {
        let claim = read(claim_ref.clone()).await?;
        let condition = match condition_ref {
            Some(reference) => read(reference.clone()).await?,
            None => String::new(),
        };
        premise_texts.push((claim, condition));
    }
    // The visible evidence changes behind each premise's citations as read
    // now: a change before this request never stales the suggestion, a later
    // one does (3.10).
    let evidence_events =
        super::context_assembler::claim_evidence_events(&s1, owner, &fold, &decision.premises);
    let premises: Vec<ClarificationPremise<'_>> = premise_refs
        .iter()
        .zip(&premise_texts)
        .zip(evidence_events)
        .map(
            |(((state, claim_ref, condition_ref, event_id), (claim, condition)), state_events)| {
                ClarificationPremise {
                    state,
                    claim,
                    condition,
                    claim_ref: claim_ref.clone(),
                    condition_ref: condition_ref.clone(),
                    event_id: *event_id,
                    state_events,
                }
            },
        )
        .collect();
    let stream_versions = clarification_stream_versions(&s1, &fold, topic_id, &decision.premises);
    let assembled = ContextAssembler::wording_clarification(WordingClarificationInput {
        wording_version,
        wording: &wording_text,
        conditions: &conditions_text,
        uncertainty: &uncertainty_text,
        decision_refs: &decision_refs,
        decision_event,
        premises: &premises,
        evidence,
        input_budget,
        approval: &approval,
        model_id,
    })?;
    let context = assembled.context;
    let omitted_perspectives = ContextAssembler::omitted_perspectives(&s1, owner, &fold, &context);
    // The originals this prompt's own records name: a request for one that
    // is already committed refuses the call before it is reported or charged.
    let deletion_roots = super::ai_impact::AiImpact::input_roots(
        &s1,
        &context.used_content,
        &context.used_event_ids,
    );
    if super::ai_impact::AiImpact::any_requested(&s1, &deletion_roots) {
        return Err(AiSessionCommandError::Conflict);
    }

    // Report the model wait before the last checks, never between them and
    // the provider call (see `ask_question_with_progress`).
    progress
        .entered(
            JobKindWire::WordingClarification,
            ProgressStageWire::ModelWait,
        )
        .await;
    // Re-check (AD-8, AD-11) right before the provider call.
    let refreshed_snapshot = reader
        .topic_access_snapshot(topic_id)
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
        || !refreshed_snapshot.facts.related.contains(&owner)
    {
        return Err(AiSessionCommandError::Conflict);
    }
    let before_model = workbench
        .workbench_snapshot(topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Conflict)?;
    let before_fold = super::workbench::Fold::from_snapshot(&before_model);
    // A premise's dependency may have gained a connector citation without
    // touching any stream this request reads, so the lineage is judged again.
    premises_sendable(&before_model, &before_fold, &decision.premises)?;
    if clarification_stream_versions(&before_model, &before_fold, topic_id, &decision.premises)
        != stream_versions
        || super::ai_impact::AiImpact::any_requested(&before_model, &deletion_roots)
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
    let admission_versions: Vec<ExpectedStreamVersion> = stream_versions
        .iter()
        .map(|(stream_id, version)| ExpectedStreamVersion {
            stream_id: *stream_id,
            version: *version,
        })
        .collect();
    // From here on the call is admitted and charged once: every failure
    // below keeps the debit and is reported as a charged failure.
    let (admission, mut answer): (_, ModelAnswer) = call_model(
        ports,
        principal,
        ModelCallSlot {
            key: &admission_key,
            request_digest: digest,
            state: &view.state,
            session_version: view.version,
            kind: ModelCallKind::WordingClarification,
            run_id: None,
            guard: TopicSnapshotGuard::approval_only(
                topic_id,
                MODEL_PROVIDER,
                MODEL_PURPOSE,
                approval_position,
            )
            .with_deletion_roots(
                before_model.access.authorization_position,
                deletion_roots.clone(),
            ),
            expected_versions: admission_versions,
            before_admission: Vec::new(),
        },
        ModelRequest {
            model_id: model_id.to_owned(),
            instructions: super::context_assembler::with_answer_language(
                context.instructions,
                answer_language,
            ),
            data: context.data,
            purpose: WORDING_CLARIFICATION_PURPOSE.to_owned(),
            topic_id,
        },
    )
    .await?;
    let recording = async {
        progress
            .entered(
                JobKindWire::WordingClarification,
                ProgressStageWire::Recording,
            )
            .await;

        // The suggestion stored is the one both snapshots agree on.
        let s2 = workbench
            .workbench_snapshot(topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Conflict)?;
        let s2_fold = super::workbench::Fold::from_snapshot(&s2);
        premises_sendable(&s2, &s2_fold, &decision.premises)?;
        if clarification_stream_versions(&s2, &s2_fold, topic_id, &decision.premises)
            != stream_versions
            || super::ai_impact::AiImpact::any_requested(&s2, &deletion_roots)
        {
            return Err(AiSessionCommandError::Conflict);
        }
        let (proposal, unchanged) = normalize_clarification(
            answer.clarification.take(),
            [&wording_text, &conditions_text, &uncertainty_text],
        )?;
        answer.clarification = Some(proposal);
        answer.inaccessible_evidence_count = context.excluded_count;
        answer.partial_perspective = PartialPerspective {
            input_budget: Some(input_budget),
            missing: omitted_perspectives,
        };
        answer.stale.clear();
        answer.coverage.clear();
        answer.key_questions.clear();
        answer.claim_draft = None;
        answer.automatic_question = None;
        answer.automatic_review = None;
        answer.automatic_context_check = None;
        answer.expert_suggestion = None;
        let to_u32 =
            |count: usize| u32::try_from(count).map_err(|_| AiSessionCommandError::Storage);
        let output = serde_json::to_string(&WordingClarificationOutput {
            answer,
            topic_version,
            wording_version,
            unchanged,
            premises_used: to_u32(assembled.premises_used)?,
            premises_omitted: to_u32(assembled.premises_omitted)?,
        })
        .map_err(|_| AiSessionCommandError::InvalidModelResponse)?;
        let request_body = serde_json::to_string(&WordingClarificationRequest {
            topic_version,
            wording_version,
        })
        .map_err(|_| AiSessionCommandError::Storage)?;
        // The approval is judged again right before the output is recorded,
        // and the commit is guarded at that position.
        let (final_approval, final_approval_position) = reader
            .current_data_processing(topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Denied)?;
        if !final_approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, topic_id) {
            return Err(AiSessionCommandError::Denied);
        }
        let (fresh_state, fresh_version) = reader
            .session_facts(session_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        let request_ref = ContentRef {
            content_id: ids.next_uuid(),
            version: 1,
        };
        let answer_ref = ContentRef {
            content_id: ids.next_uuid(),
            version: 1,
        };
        let question_event_id = ids.next_event_id();
        let command = AskQuestion {
            session_id,
            owner_id: owner,
            question: request_ref.clone(),
            answer: answer_ref.clone(),
            used_content: context.used_content,
            used_event_ids: context.used_event_ids,
            model_id: model_id.to_owned(),
            assembly_version: WORDING_CLARIFICATION_ASSEMBLY_VERSION.to_owned(),
            authorization_position: i64::try_from(
                topic_access.authorization_position.max(approval_position),
            )
            .map_err(|_| AiSessionCommandError::Storage)?,
            excluded_count: context.excluded_count,
            excluded_reason: context.excluded_reason,
            facilitation_mode: None,
        };
        let events = ideapot_domain::ai_session::decide_wording_clarification(
            &fresh_state,
            command,
            &admission,
        )
        .map_err(|_| AiSessionCommandError::BudgetExhausted)?;
        let recorded = events
            .into_iter()
            .map(|event| {
                if matches!(&event, crate::AiSessionEvent::QuestionAnswered { .. }) {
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
        let result = AiSessionResult {
            session_id,
            topic_id,
            remaining: fresh_state
                .question_limit
                .saturating_sub(fresh_state.questions_used),
            answer: None,
            facilitation_mode: None,
            cursor: String::new(),
        };
        let result_bytes =
            serde_json::to_vec(&result).map_err(|_| AiSessionCommandError::Storage)?;
        let mut expected_versions: Vec<_> = stream_versions
            .into_iter()
            .map(|(stream_id, version)| ExpectedStreamVersion { stream_id, version })
            .collect();
        expected_versions.push(ExpectedStreamVersion {
            stream_id: session_id,
            version: fresh_version,
        });
        let receipt = commit
            .commit(CommitBatch {
                // Only the approval is guarded (4.9): other members'
                // statements, alignments and material activity neither
                // conflict with this request nor are blocked by it. Every
                // declared stream is visible to the requester.
                topic_guard: Some(
                    TopicSnapshotGuard::approval_only(
                        topic_id,
                        MODEL_PROVIDER,
                        MODEL_PURPOSE,
                        final_approval_position,
                    )
                    .with_deletion_roots(s2.access.authorization_position, deletion_roots),
                ),
                expected_versions,
                events: recorded,
                content_writes: vec![
                    ContentWrite {
                        reference: request_ref,
                        body: request_body,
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
            .map_err(map_commit)?;
        decode_result(
            receipt.result_bytes,
            receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
        )
    }
    .await;
    recording.map_err(charged)
}

/// One stored suggestion, ready to render. Carries no ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordingClarificationView {
    /// 1-based in ledger order.
    pub number: u32,
    pub topic_version: u64,
    pub wording_version: u64,
    pub unchanged: bool,
    pub wording: String,
    pub conditions: Option<String>,
    pub uncertainty: Option<String>,
    pub change_points: Vec<MeaningChangePoint>,
    pub premises_used: u32,
    pub premises_omitted: u32,
    /// Visible perspective records the AI was not given, by kind. `None` for
    /// a suggestion made before this was captured (no backfill), and once the
    /// source is revoked.
    pub perspective_omissions: Option<PerspectiveOmissionsWire>,
    /// Current evidence reasons (`AiImpact`). Version changes are compared
    /// by the screen against the current S-08 versions. A revoked source
    /// always carries `SourceWithdrawn` or `OriginalLocationUnavailable`.
    pub stale: Vec<AiStaleReasonWire>,
}

/// Presents the viewer's stored suggestions from the snapshot they already
/// took. A suggestion whose source was withdrawn or is no longer readable
/// keeps only its numbers and reasons: the proposed text, its change points
/// and everything disclosed about its input are dropped before it is
/// serialized.
pub fn present_wording_clarifications(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    view: &AiSessionView,
    impact: &super::ai_impact::AiImpact,
) -> Result<Vec<WordingClarificationView>, AiSessionCommandError> {
    if view.wording_clarifications.is_empty() {
        return Ok(Vec::new());
    }
    let (lost, fold) = super::key_questions::LostTitles::of(viewer, snapshot);
    // Built once, and only when a stored suggestion captured omissions.
    let mut readable: Option<super::context_assembler::ReadableTargets> = None;
    view.wording_clarifications
        .iter()
        .enumerate()
        .map(|(index, turn)| {
            let parsed = match serde_json::from_str::<WordingClarificationOutput>(&turn.answer) {
                Ok(output) => Some(output),
                // The output of an erased answer: it keeps no numbers, and it
                // is revoked below by the same request that erased it.
                Err(_) if impact.withholds(turn.answer_ref.content_id) => None,
                Err(_) => return Err(AiSessionCommandError::Storage),
            };
            let number = u32::try_from(index + 1).map_err(|_| AiSessionCommandError::Storage)?;
            let mut stale = impact.shown_stale(turn.answer_ref.content_id);
            let revoked = super::key_questions::source_state(&lost, impact, turn)
                == super::key_questions::ProposalSource::Revoked;
            if revoked {
                if !stale.iter().any(|reason| {
                    matches!(
                        reason,
                        AiStaleReasonWire::SourceWithdrawn
                            | AiStaleReasonWire::OriginalLocationUnavailable
                            | AiStaleReasonWire::SourceDeletionRequested
                    )
                }) {
                    stale.push(AiStaleReasonWire::SourceWithdrawn);
                }
                return Ok(WordingClarificationView {
                    number,
                    topic_version: parsed.as_ref().map_or(0, |output| output.topic_version),
                    wording_version: parsed.as_ref().map_or(0, |output| output.wording_version),
                    unchanged: false,
                    wording: String::new(),
                    conditions: None,
                    uncertainty: None,
                    change_points: Vec::new(),
                    premises_used: 0,
                    premises_omitted: 0,
                    perspective_omissions: None,
                    stale,
                });
            }
            let output = parsed.ok_or(AiSessionCommandError::Storage)?;
            let proposal = output
                .answer
                .clarification
                .ok_or(AiSessionCommandError::Storage)?;
            let optional = |text: String| (!text.is_empty()).then_some(text);
            let captured = output.answer.partial_perspective;
            let perspective_omissions = captured.input_budget.map(|_| {
                // The capture-time kind stays; only a target still readable counts.
                let still_visible: Vec<MissingPerspective> = captured
                    .missing
                    .into_iter()
                    .filter(|missing| {
                        readable
                            .get_or_insert_with(|| {
                                super::context_assembler::ReadableTargets::new(
                                    snapshot, viewer, &fold,
                                )
                            })
                            .contains(&missing.target)
                    })
                    .collect();
                let counts = missing_perspective_counts(&still_visible);
                let count = |index: usize| u32::try_from(counts[index]).unwrap_or(u32::MAX);
                PerspectiveOmissionsWire {
                    unresolved_dissent: count(0),
                    condition: count(1),
                    uncertainty: count(2),
                    objection: count(3),
                }
            });
            Ok(WordingClarificationView {
                number,
                topic_version: output.topic_version,
                wording_version: output.wording_version,
                unchanged: output.unchanged,
                wording: proposal.wording,
                conditions: optional(proposal.conditions),
                uncertainty: optional(proposal.uncertainty),
                change_points: proposal.change_points,
                premises_used: output.premises_used,
                premises_omitted: output.premises_omitted,
                perspective_omissions,
                stale,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClarifiedField;

    fn proposal(
        wording: &str,
        conditions: &str,
        uncertainty: &str,
        points: &[(ClarifiedField, &str)],
    ) -> Option<WordingClarificationProposal> {
        Some(WordingClarificationProposal {
            wording: wording.into(),
            conditions: conditions.into(),
            uncertainty: uncertainty.into(),
            change_points: points
                .iter()
                .map(|(field, point)| MeaningChangePoint {
                    field: *field,
                    point: (*point).into(),
                })
                .collect(),
        })
    }

    const CURRENT: [&str; 3] = ["Adopt a pilot", "Only reversible", ""];
    const INVALID: Result<(WordingClarificationProposal, bool), AiSessionCommandError> =
        Err(AiSessionCommandError::InvalidModelResponse);

    #[test]
    fn missing_suggestion_is_invalid() {
        assert_eq!(normalize_clarification(None, CURRENT), INVALID);
    }

    #[test]
    fn fields_normalize_line_breaks_and_tabs_then_trim() {
        let (normalized, unchanged) = normalize_clarification(
            proposal(
                "  Adopt\r\na\rpilot\tnow \n",
                "\tOnly\r\nreversible ",
                "",
                &[(ClarifiedField::Wording, "  may\nnarrow\tscope ")],
            ),
            CURRENT,
        )
        .unwrap();
        assert!(!unchanged);
        assert_eq!(normalized.wording, "Adopt\na\npilot now");
        assert_eq!(normalized.conditions, "Only\nreversible");
        assert_eq!(normalized.uncertainty, "");
        assert_eq!(normalized.change_points[0].point, "may narrow scope");
    }

    #[test]
    fn other_control_characters_are_invalid_in_every_field_and_point() {
        let point = [(ClarifiedField::Wording, "point")];
        for bad in ["a\u{0}b", "a\u{7}b", "a\u{1b}[31mb", "a\u{85}b"] {
            assert_eq!(
                normalize_clarification(proposal(bad, "", "", &point), CURRENT),
                INVALID
            );
            assert_eq!(
                normalize_clarification(proposal("w", bad, "", &point), CURRENT),
                INVALID
            );
            assert_eq!(
                normalize_clarification(proposal("w", "", bad, &point), CURRENT),
                INVALID
            );
            assert_eq!(
                normalize_clarification(
                    proposal("w", "", "", &[(ClarifiedField::Conditions, bad)]),
                    CURRENT
                ),
                INVALID
            );
        }
    }

    #[test]
    fn field_length_bounds_are_in_characters() {
        let point = [(ClarifiedField::Wording, "point")];
        let max = "가".repeat(MAX_FIELD_CHARS);
        let over = "가".repeat(MAX_FIELD_CHARS + 1);
        assert!(normalize_clarification(proposal(&max, &max, &max, &point), CURRENT).is_ok());
        for (wording, conditions, uncertainty) in [
            ("", "", ""),
            ("  \r\n\t ", "", ""),
            (over.as_str(), "", ""),
            ("w", over.as_str(), ""),
            ("w", "", over.as_str()),
        ] {
            assert_eq!(
                normalize_clarification(
                    proposal(wording, conditions, uncertainty, &point),
                    CURRENT
                ),
                INVALID
            );
        }
        // Empty conditions and uncertainty mean none.
        assert!(normalize_clarification(proposal("w", "", "", &point), CURRENT).is_ok());
    }

    #[test]
    fn change_points_are_bounded_single_lines() {
        let max_point = "p".repeat(300);
        let eight = vec![(ClarifiedField::Uncertainty, max_point.as_str()); 8];
        assert!(normalize_clarification(proposal("w", "", "", &eight), CURRENT).is_ok());
        let nine = vec![(ClarifiedField::Uncertainty, "p"); 9];
        assert_eq!(
            normalize_clarification(proposal("w", "", "", &nine), CURRENT),
            INVALID
        );
        let long = "p".repeat(301);
        for bad in [long.as_str(), "", "  \n\t "] {
            assert_eq!(
                normalize_clarification(
                    proposal("w", "", "", &[(ClarifiedField::Wording, bad)]),
                    CURRENT
                ),
                INVALID
            );
        }
    }

    #[test]
    fn unchanged_is_judged_after_normalization_and_clears_points() {
        let (normalized, unchanged) = normalize_clarification(
            proposal(
                " Adopt a pilot\r\n",
                "Only reversible\t",
                "",
                &[(ClarifiedField::Wording, "point")],
            ),
            CURRENT,
        )
        .unwrap();
        assert!(unchanged);
        assert!(normalized.change_points.is_empty());
        // Stored text is normalized the same way before comparing.
        assert_eq!(
            normalize_clarification(
                proposal("Adopt a pilot", "Only reversible", "", &[]),
                ["  Adopt a pilot\r\n", "Only reversible", "  "],
            )
            .map(|(_, unchanged)| unchanged),
            Ok(true)
        );
    }

    #[test]
    fn a_changed_suggestion_without_points_is_invalid() {
        assert_eq!(
            normalize_clarification(
                proposal("Adopt a pilot", "Only reversible", "Cost", &[]),
                CURRENT
            ),
            INVALID
        );
    }

    #[test]
    fn digest_binds_session_and_both_versions() {
        let session = Uuid::from_u128(1);
        let base = request_digest(session, 4, 1);
        assert_eq!(base, request_digest(session, 4, 1));
        assert_ne!(base, request_digest(Uuid::from_u128(2), 4, 1));
        assert_ne!(base, request_digest(session, 5, 1));
        assert_ne!(base, request_digest(session, 4, 2));
        assert_ne!(base, request_digest(session, 1, 4));
    }
}
