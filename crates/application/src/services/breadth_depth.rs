// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The private AI breadth and depth check: a session command that follows the
//! private-question path step for step and records only existing events. Its
//! output is split off the Q&A turns on read, so it is visible to its owner alone.

use super::data_processing::{MODEL_PROVIDER, MODEL_PURPOSE};
use std::collections::BTreeSet;

use super::ai_session::{
    decode_result, map_commit, principal_id, record, record_with_id, AiSessionCommandError,
    AiSessionModelPorts, AiSessionResult,
};
use super::model_admission::{call_model, charged, ModelCallSlot};
use super::LineProblem;
use crate::{
    ports::{
        AccessReadPort, CommitBatch, ContentWrite, ExpectedStreamVersion, IdempotencyKey,
        IdempotencyRecord, JobProgress, ModelRequest, NoProgress, TopicSnapshotGuard,
    },
    AiSessionView, AreaImportance, AskQuestion, BreadthDepthCheckOutput, BreadthDepthCheckRequest,
    CheckArea, CoverageLevel, DataProcessingApprovalSet, DomainEvent, EventId, EvidenceCandidate,
    ModelAnswer, Principal, RecordsUsed, Uuid, WorkbenchSnapshot, BREADTH_DEPTH_CHECK_PURPOSE,
};
use ideapot_domain::ai_session::{expert_recipient_eligible, ModelCallKind};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{JobKindWire, MessageCodeWire, ProgressStageWire};

const MAX_AREAS: usize = 5;
const MAX_AREA_CHARS: usize = 80;

/// Trims, bounds and de-duplicates the requested areas. Pure, so a rejected
/// request reads nothing and calls no model.
fn validate_areas(areas: Vec<CheckArea>) -> Result<Vec<CheckArea>, AiSessionCommandError> {
    if areas.len() > MAX_AREAS {
        return Err(AiSessionCommandError::Invalid(
            MessageCodeWire::TooManyAreas {
                limit: MAX_AREAS as u64,
            },
        ));
    }
    let mut validated = Vec::with_capacity(areas.len());
    let mut seen = BTreeSet::new();
    for area in areas {
        let label = match super::one_line(&area.label, MAX_AREA_CHARS) {
            Ok(label) => label,
            Err(LineProblem::Empty) => {
                return Err(AiSessionCommandError::Invalid(MessageCodeWire::AreaBlank))
            }
            Err(LineProblem::Control) => {
                return Err(AiSessionCommandError::Invalid(
                    MessageCodeWire::AreaMultiline,
                ))
            }
            Err(LineProblem::TooLong) => {
                return Err(AiSessionCommandError::Invalid(
                    MessageCodeWire::AreaTooLong {
                        limit: MAX_AREA_CHARS as u64,
                    },
                ))
            }
        };
        if !seen.insert(ideapot_wire::normalize_reuse_question(label)) {
            return Err(AiSessionCommandError::Invalid(
                MessageCodeWire::DuplicateArea,
            ));
        }
        validated.push(CheckArea {
            label: label.to_owned(),
            importance: area.importance,
        });
    }
    Ok(validated)
}

fn request_digest(session_id: Uuid, areas: &[CheckArea]) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(b"breadth-depth-check-v1");
    digest.update(session_id.as_bytes());
    digest.update(u32::try_from(areas.len()).unwrap_or(u32::MAX).to_be_bytes());
    for area in areas {
        digest.update([match area.importance {
            AreaImportance::Normal => 0u8,
            AreaImportance::High => 1u8,
        }]);
        digest.update((area.label.len() as u64).to_be_bytes());
        digest.update(area.label.as_bytes());
    }
    digest.finalize().into()
}

/// Related members the requester may see (current member, current related,
/// not the requester) in member id order, and those of them without a
/// contribution in records the requester can access. Both lists derive from
/// one snapshot and only from records the requester may read, so hidden
/// activity cannot change them.
fn members_of(requester: Uuid, snapshot: &WorkbenchSnapshot) -> (Vec<Uuid>, Vec<Uuid>) {
    let facts = &snapshot.access.facts;
    let considered: Vec<Uuid> = facts
        .related
        .iter()
        .copied()
        .filter(|member| expert_recipient_eligible(facts, requester, *member))
        .collect();
    let contributors = super::workbench::visible_contributors(requester, snapshot);
    let unrepresented = considered
        .iter()
        .copied()
        .filter(|member| !contributors.contains(member))
        .collect();
    (considered, unrepresented)
}

fn last_related_event(snapshot: &WorkbenchSnapshot, member: Uuid) -> Option<EventId> {
    snapshot.events.iter().rev().find_map(|recorded| {
        matches!(&recorded.event, DomainEvent::TopicMemberRelated(event) if event.member_id == member)
            .then_some(recorded.header.event_id)
    })
}

/// A coverage list the product can show: non-empty, requested numbers inside
/// `1..=requested` and unique, designated areas named.
fn coverage_valid(answer: &ModelAnswer, requested: usize) -> bool {
    if answer.coverage.is_empty() {
        return false;
    }
    let mut numbers = BTreeSet::new();
    answer
        .coverage
        .iter()
        .all(|finding| match finding.requested_area {
            Some(number) => {
                usize::try_from(number).is_ok_and(|n| (1..=requested).contains(&n))
                    && numbers.insert(number)
            }
            None => !finding.label.trim().is_empty(),
        })
}

/// Proposals the product can show: at most 5, each question and possible
/// misunderstanding 1-300 characters, at most 3 misunderstandings per
/// question, and no two questions equivalent. Stores the trimmed values; zero
/// proposals is valid.
fn normalize_proposals(answer: &mut ModelAnswer) -> bool {
    if answer.key_questions.len() > ideapot_domain::ai_session::MAX_ADOPTED_KEY_QUESTIONS {
        return false;
    }
    let mut seen = BTreeSet::new();
    for proposal in &mut answer.key_questions {
        let Some(question) = super::proposal_text(&proposal.question) else {
            return false;
        };
        if proposal.misunderstandings.len()
            > ideapot_domain::ai_session::MAX_KEY_QUESTION_MISUNDERSTANDINGS
        {
            return false;
        }
        let mut misunderstandings = Vec::with_capacity(proposal.misunderstandings.len());
        for misunderstanding in &proposal.misunderstandings {
            let Some(text) = super::proposal_text(misunderstanding) else {
                return false;
            };
            misunderstandings.push(text);
        }
        if !seen.insert(ideapot_wire::normalize_reuse_question(&question)) {
            return false;
        }
        proposal.question = question;
        proposal.misunderstandings = misunderstandings;
    }
    true
}

/// One breadth and depth check: the session, the command id, the requested
/// areas and the model settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckBreadthDepthRequest<'a> {
    pub session_id: Uuid,
    pub command_id: Uuid,
    pub areas: Vec<CheckArea>,
    pub model_id: &'a str,
    pub input_budget: Option<u32>,
    /// The screen language, read when the command first runs; never part of
    /// the command's digest.
    pub answer_language: crate::AnswerLanguage,
}

/// Runs the owner's breadth and depth check. Judgement order, errors, budget,
/// processing approval and atomic commit mirror `ask_question`.
pub async fn check_breadth_depth(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    request: CheckBreadthDepthRequest<'_>,
) -> Result<AiSessionResult, AiSessionCommandError> {
    check_breadth_depth_with_progress(ports, principal, request, &NoProgress).await
}

/// [`check_breadth_depth`] reporting each stage it enters to `progress`:
/// context assembly once the areas, authorization, limit and approval have
/// passed; model wait once the context is assembled, before the last checks
/// of access, context and approval that precede the model call; recording
/// once the model has answered. A refusal before authorization, a replayed
/// command and a failure end the stages where they occur.
pub async fn check_breadth_depth_with_progress(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    request: CheckBreadthDepthRequest<'_>,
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
    let CheckBreadthDepthRequest {
        session_id,
        command_id,
        areas,
        model_id,
        input_budget,
        answer_language,
    } = request;
    let owner = principal_id(principal)?;
    let areas = validate_areas(areas)?;
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "BreadthDepthCheck".into(),
        scope_marker: session_id.to_string(),
        key: command_id,
    };
    let digest = request_digest(session_id, &areas);
    let admission_key = IdempotencyKey {
        command_type: "BreadthDepthCheckModelCall".into(),
        ..key.clone()
    };
    // Held across lookup, provider I/O and the atomic commit so only one
    // concurrent request can invoke the model.
    let _command_guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    if let Some(receipt) = commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit)?
    {
        // A replay is served only to a principal who may still own this session.
        let (replayed_state, _) = reader
            .session_facts(session_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        let replayed_topic = reader
            .topic_access_snapshot(replayed_state.topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        if !super::access::AccessService::<dyn AccessReadPort>::session_decision(
            owner,
            &replayed_topic,
            replayed_state.owner_id,
        )
        .allowed
        {
            return Err(AiSessionCommandError::NotFound);
        }
        let replayed = decode_result(
            receipt.result_bytes,
            receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
        )?;
        return super::ai_session::withhold_replay(reader, workbench, owner, command_id, replayed)
            .await;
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
    super::model_admission::ensure_not_admitted(commit, &admission_key, digest).await?;
    let view: AiSessionView = reader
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
            JobKindWire::BreadthDepthCheck,
            ProgressStageWire::ContextAssembly,
        )
        .await;
    let request_ref = crate::ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    };
    let answer_ref = crate::ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    };
    let question_event_id = ids.next_event_id();
    let topic = reader
        .topic_content(view.state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let s1 = workbench
        .workbench_snapshot(view.state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if s1.access.facts.version != topic_snapshot.facts.version {
        return Err(AiSessionCommandError::Conflict);
    }

    // Context from s1 only: records the requester may read (AD-8).
    let fold = super::workbench::Fold::from_snapshot(&s1);
    let (considered, unrepresented) = members_of(owner, &s1);
    let mut member_reasons = Vec::with_capacity(considered.len());
    let mut evidence_candidates = Vec::with_capacity(3 + considered.len());
    for candidate in [
        (topic.title.clone(), None, None),
        (topic.purpose.clone(), None, None),
        (request_ref.clone(), Some(owner), Some(question_event_id)),
    ] {
        evidence_candidates.push(EvidenceCandidate {
            reference: candidate.0,
            topic_id: view.state.topic_id,
            private_owner: candidate.1,
            shared_recipients: Default::default(),
            event_id: candidate.2,
        });
    }
    for member in &considered {
        let reason = fold
            .related
            .get(member)
            .ok_or(AiSessionCommandError::Storage)?
            .clone();
        evidence_candidates.push(EvidenceCandidate {
            reference: reason.clone(),
            topic_id: view.state.topic_id,
            private_owner: None,
            shared_recipients: Default::default(),
            event_id: last_related_event(&s1, *member),
        });
        member_reasons.push(reason);
    }
    // The requester's own participation reason and the topic's common key
    // questions are topic-member records, inside the same approved scope.
    let requester_reason_ref =
        if s1.access.facts.members.contains(&owner) && s1.access.facts.related.contains(&owner) {
            fold.related.get(&owner).cloned()
        } else {
            None
        };
    if let Some(reason) = &requester_reason_ref {
        evidence_candidates.push(EvidenceCandidate {
            reference: reason.clone(),
            topic_id: view.state.topic_id,
            private_owner: None,
            shared_recipients: Default::default(),
            event_id: last_related_event(&s1, owner),
        });
    }
    let common_question_refs: Vec<(crate::ContentRef, EventId)> = s1
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::TopicKeyQuestionPosed(event)
                if event.topic_id == view.state.topic_id
                    && recorded.header.stream_id == view.state.topic_id =>
            {
                Some((event.question.clone(), recorded.header.event_id))
            }
            _ => None,
        })
        .collect();
    for (reference, event_id) in &common_question_refs {
        evidence_candidates.push(EvidenceCandidate {
            reference: reference.clone(),
            topic_id: view.state.topic_id,
            private_owner: None,
            shared_recipients: Default::default(),
            event_id: Some(*event_id),
        });
    }
    let allowed_materials = super::workbench::allowed_materials(owner, &s1, &fold);
    let mut material_ids = Vec::new();
    let mut material_titles = Vec::new();
    for (id, material) in &fold.materials {
        if !allowed_materials.contains(id) || material.ai_excluded() {
            continue;
        }
        if !approval.permits(
            MODEL_PROVIDER,
            model_id,
            MODEL_PURPOSE,
            material.registration.topic_id,
        ) {
            return Err(AiSessionCommandError::Denied);
        }
        material_ids.push(*id);
        material_titles.push(material.registration.title.clone());
    }
    let context_versions = super::context_assembler::ContextAssembler::context_stream_versions(
        &s1,
        owner,
        &material_ids,
    );
    let carried =
        super::context_assembler::ContextAssembler::perspectives_unrequested(&s1, owner, &fold);
    let withheld = carried.markers();
    let perspective_records = carried.records;
    for record in &perspective_records {
        evidence_candidates.extend(record.candidates.iter().cloned());
    }
    let evidence = super::access::AccessService::<dyn AccessReadPort>::filter_evidence_snapshot(
        owner,
        evidence_candidates,
        std::slice::from_ref(&topic_snapshot),
    );
    if member_reasons.iter().any(|reason| {
        !evidence
            .allowed
            .iter()
            .any(|candidate| candidate.reference == *reason)
    }) {
        return Err(AiSessionCommandError::Conflict);
    }
    let read = |reference: crate::ContentRef| async move {
        content
            .get(&reference)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Storage)
    };
    let allowed_ref = |reference: &crate::ContentRef| {
        evidence
            .allowed
            .iter()
            .any(|candidate| candidate.reference == *reference)
    };
    let title = if allowed_ref(&topic.title) {
        read(topic.title.clone()).await?
    } else {
        String::new()
    };
    let purpose = if allowed_ref(&topic.purpose) {
        read(topic.purpose.clone()).await?
    } else {
        String::new()
    };
    let mut members = Vec::with_capacity(considered.len());
    for (member, reason) in considered.iter().zip(&member_reasons) {
        members.push((read(reason.clone()).await?, !unrepresented.contains(member)));
    }
    let mut requester_reason_text = None;
    if let Some(reason) = requester_reason_ref.as_ref().filter(|r| allowed_ref(r)) {
        requester_reason_text = Some(read(reason.clone()).await?);
    }
    let mut common_questions = Vec::with_capacity(common_question_refs.len());
    let mut common_question_used = Vec::with_capacity(common_question_refs.len());
    for (reference, _) in &common_question_refs {
        if allowed_ref(reference) {
            common_questions.push(read(reference.clone()).await?);
            common_question_used.push(reference.clone());
        }
    }
    let mut materials = Vec::with_capacity(material_titles.len());
    for reference in material_titles {
        let text = read(reference.clone()).await?;
        materials.push((reference, text));
    }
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
            bodies.push(read(candidate.reference.clone()).await?);
        }
        perspectives.push((record, bodies));
    }
    let mut fixed = vec![
        topic.title.clone(),
        topic.purpose.clone(),
        request_ref.clone(),
    ];
    fixed.extend(member_reasons.iter().cloned());
    // Evidence used lists exactly what the prompt carries: the reason only
    // when its text was read above.
    fixed.extend(
        requester_reason_ref
            .iter()
            .filter(|r| allowed_ref(r))
            .cloned(),
    );
    fixed.extend(common_question_used);
    let (context, perspective_records_used) =
        super::context_assembler::ContextAssembler::breadth_depth_check(
            super::context_assembler::BreadthDepthCheckInput {
                title: &title,
                purpose: &purpose,
                areas: &areas,
                requester_reason: requester_reason_text.as_deref(),
                members: &members,
                common_questions: &common_questions,
                materials: &materials,
                evidence,
                fixed: &fixed,
                perspectives,
                withheld,
                input_budget,
                approval: &approval,
                model_id,
            },
        )?;

    // Report the model wait before the last checks, never between them and
    // the provider call (see `ask_question_with_progress`).
    progress
        .entered(JobKindWire::BreadthDepthCheck, ProgressStageWire::ModelWait)
        .await;
    // Re-check (AD-8, AD-11) right before the provider call.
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
    let before_model = workbench
        .workbench_snapshot(view.state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Conflict)?;
    if super::context_assembler::ContextAssembler::context_stream_versions(
        &before_model,
        owner,
        &material_ids,
    ) != context_versions
    {
        return Err(AiSessionCommandError::Conflict);
    }
    let (refreshed_approval, refreshed_approval_position) = reader
        .current_data_processing(view.state.topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Denied)?;
    if !refreshed_approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, view.state.topic_id) {
        return Err(AiSessionCommandError::Denied);
    }
    let approval_position = approval_position.max(refreshed_approval_position);
    let admission_versions: Vec<ExpectedStreamVersion> = context_versions
        .iter()
        .map(|(stream_id, version)| ExpectedStreamVersion {
            stream_id: *stream_id,
            version: *version,
        })
        .collect();
    // From here on the call is admitted and charged once: every failure
    // below keeps the debit and is reported as a charged failure.
    let (admission, mut answer) = call_model(
        ports,
        principal,
        ModelCallSlot {
            key: &admission_key,
            request_digest: digest,
            state: &view.state,
            session_version: view.version,
            kind: ModelCallKind::BreadthDepthCheck,
            run_id: None,
            guard: TopicSnapshotGuard::approval_only(
                view.state.topic_id,
                MODEL_PROVIDER,
                MODEL_PURPOSE,
                approval_position,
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
            purpose: BREADTH_DEPTH_CHECK_PURPOSE.to_owned(),
            topic_id: view.state.topic_id,
        },
    )
    .await?;
    let recording = async {
        progress
            .entered(JobKindWire::BreadthDepthCheck, ProgressStageWire::Recording)
            .await;

        // The member result stored is the one both snapshots agree on.
        let s2 = workbench
            .workbench_snapshot(view.state.topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Conflict)?;
        if super::context_assembler::ContextAssembler::context_stream_versions(
            &s2,
            owner,
            &material_ids,
        ) != context_versions
            || members_of(owner, &s2) != (considered.clone(), unrepresented.clone())
        {
            return Err(AiSessionCommandError::Conflict);
        }
        if !coverage_valid(&answer, areas.len()) {
            return Err(AiSessionCommandError::InvalidModelResponse);
        }
        if !normalize_proposals(&mut answer) {
            return Err(AiSessionCommandError::InvalidModelResponse);
        }
        answer.inaccessible_evidence_count = context.excluded_count;
        answer.partial_perspective = context.partial_perspective;
        answer.stale.clear();
        answer.clarification = None;
        answer.claim_draft = None;
        answer.automatic_question = None;
        answer.automatic_review = None;
        answer.automatic_context_check = None;
        answer.expert_suggestion = None;
        let to_u32 =
            |count: usize| u32::try_from(count).map_err(|_| AiSessionCommandError::Storage);
        let output = serde_json::to_string(&BreadthDepthCheckOutput {
            answer,
            considered_members: considered.clone(),
            unrepresented_members: unrepresented,
            records_used: RecordsUsed {
                perspective_records: to_u32(perspective_records_used)?,
                materials: to_u32(materials.len())?,
                related_reasons: to_u32(members.len())?,
            },
        })
        .map_err(|_| AiSessionCommandError::InvalidModelResponse)?;
        let request_body = serde_json::to_string(&BreadthDepthCheckRequest { areas })
            .map_err(|_| AiSessionCommandError::Storage)?;
        // The approval is judged again right before the output is recorded,
        // and the commit is guarded at that position.
        let (final_approval, final_approval_position) = reader
            .current_data_processing(view.state.topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Denied)?;
        if !final_approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, view.state.topic_id) {
            return Err(AiSessionCommandError::Denied);
        }
        let (fresh_state, fresh_version) = reader
            .session_facts(session_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        let command = AskQuestion {
            session_id,
            owner_id: owner,
            question: request_ref.clone(),
            answer: answer_ref.clone(),
            used_content: context.used_content,
            used_event_ids: context.used_event_ids,
            model_id: model_id.to_owned(),
            assembly_version: super::context_assembler::BREADTH_DEPTH_ASSEMBLY_VERSION.to_owned(),
            authorization_position: i64::try_from(
                topic_access.authorization_position.max(approval_position),
            )
            .map_err(|_| AiSessionCommandError::Storage)?,
            excluded_count: context.excluded_count,
            excluded_reason: context.excluded_reason,
            facilitation_mode: None,
        };
        let events = ideapot_domain::ai_session::decide_breadth_depth_check(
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
            topic_id: view.state.topic_id,
            remaining: fresh_state
                .question_limit
                .saturating_sub(fresh_state.questions_used),
            answer: None,
            facilitation_mode: None,
            cursor: String::new(),
        };
        let result_bytes =
            serde_json::to_vec(&result).map_err(|_| AiSessionCommandError::Storage)?;
        let mut expected_versions: Vec<_> = context_versions
            .into_iter()
            .map(|(stream_id, version)| ExpectedStreamVersion { stream_id, version })
            .collect();
        expected_versions.push(ExpectedStreamVersion {
            stream_id: session_id,
            version: fresh_version,
        });
        let receipt = commit
            .commit(CommitBatch {
                topic_guard: Some(TopicSnapshotGuard::approval_only(
                    view.state.topic_id,
                    MODEL_PROVIDER,
                    MODEL_PURPOSE,
                    final_approval_position,
                )),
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

/// One area row of a stored check, ready to render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreadthDepthAreaView {
    pub label: String,
    pub importance: AreaImportance,
    /// `true` for the requester's own area, `false` for one the AI designated.
    pub requested: bool,
    /// `None` when the AI returned nothing for a requested area.
    pub level: Option<CoverageLevel>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingMemberView {
    pub member_id: Uuid,
    pub handle: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreadthDepthCheckView {
    /// The id of the stored result; also what `AiImpact` reports on.
    pub check_id: Uuid,
    pub areas: Vec<BreadthDepthAreaView>,
    /// The stored answer with the current stale reasons.
    pub answer: ModelAnswer,
    /// Stored unrepresented members who are still eligible related members.
    pub missing_members: Vec<MissingMemberView>,
    /// The eligible related set differs from the one the check considered.
    pub members_changed: bool,
    pub records_used: RecordsUsed,
    /// Key questions the check proposed, judged now; `None` when it proposed
    /// none. The proposals are not in `answer`.
    pub proposals: Option<super::key_questions::ProposalsView>,
}

/// Presents the viewer's stored checks from the snapshot they already took.
/// Members are re-judged now, so a removed or unrelated member leaves no
/// handle and no count behind.
pub fn present_breadth_depth_checks(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    view: &AiSessionView,
    impact: &super::ai_impact::AiImpact,
) -> Result<Vec<BreadthDepthCheckView>, AiSessionCommandError> {
    let facts = &snapshot.access.facts;
    let eligible_now: BTreeSet<Uuid> = facts
        .related
        .iter()
        .copied()
        .filter(|member| expert_recipient_eligible(facts, viewer, *member))
        .collect();
    let sources = super::key_questions::proposal_sources(viewer, snapshot, view, impact);
    let current_set =
        super::key_questions::key_question_set_status(viewer, snapshot, view, impact)?;
    view.breadth_depth_checks
        .iter()
        .zip(sources)
        .map(|(check, source)| {
            let request: BreadthDepthCheckRequest = serde_json::from_str(&check.question)
                .map_err(|_| AiSessionCommandError::Storage)?;
            let withheld = impact.withholds(check.answer_ref.content_id);
            let mut output: BreadthDepthCheckOutput = match serde_json::from_str(&check.answer) {
                Ok(output) => output,
                // The output of an erased answer: no findings, members or
                // counts are left to show.
                Err(_) if withheld => BreadthDepthCheckOutput {
                    answer: crate::ModelAnswer::withheld(),
                    considered_members: Vec::new(),
                    unrepresented_members: Vec::new(),
                    records_used: crate::RecordsUsed::default(),
                },
                Err(_) => return Err(AiSessionCommandError::Storage),
            };
            // Made from an original whose deletion was requested: the areas
            // the member named stay, the AI's findings and proposals do not.
            if withheld {
                output.answer = crate::ModelAnswer::withheld();
            }
            let mut areas: Vec<BreadthDepthAreaView> = request
                .areas
                .iter()
                .enumerate()
                .map(|(index, area)| {
                    let finding =
                        output.answer.coverage.iter().find(|finding| {
                            finding.requested_area == u32::try_from(index + 1).ok()
                        });
                    BreadthDepthAreaView {
                        label: area.label.clone(),
                        importance: area.importance,
                        requested: true,
                        level: finding.map(|finding| finding.level),
                        note: finding
                            .map(|finding| finding.note.trim().to_owned())
                            .filter(|note| !note.is_empty()),
                    }
                })
                .collect();
            areas.extend(
                output
                    .answer
                    .coverage
                    .iter()
                    .filter(|finding| finding.requested_area.is_none())
                    .map(|finding| BreadthDepthAreaView {
                        label: finding.label.trim().to_owned(),
                        importance: AreaImportance::Normal,
                        requested: false,
                        level: Some(finding.level),
                        note: Some(finding.note.trim().to_owned()).filter(|note| !note.is_empty()),
                    }),
            );
            let stored: BTreeSet<Uuid> = output.considered_members.iter().copied().collect();
            let mut answer = output.answer;
            impact.present(check.answer_ref.content_id, &mut answer);
            let proposals = super::key_questions::present_proposals(
                source,
                check,
                &std::mem::take(&mut answer.key_questions),
                current_set.as_ref(),
            );
            Ok(BreadthDepthCheckView {
                check_id: check.answer_ref.content_id,
                areas,
                answer,
                missing_members: output
                    .unrepresented_members
                    .iter()
                    .filter(|member| eligible_now.contains(member))
                    .map(|member| MissingMemberView {
                        member_id: *member,
                        handle: super::workbench::handle(snapshot, *member),
                    })
                    .collect(),
                members_changed: stored != eligible_now,
                records_used: output.records_used,
                proposals,
            })
        })
        .collect()
}
