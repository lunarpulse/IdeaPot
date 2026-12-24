// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The private AI claim draft: a session command that proposes one claim text
//! from the owner's explicitly selected, exact material versions, with
//! server-verified citation positions. It follows the private-question path
//! step for step, records only existing question events and is split off the
//! Q&A turns on read, so only its owner sees it. Generating, reviewing or
//! editing a draft writes no claim; a person adopts it through the ordinary
//! claim command, which asks [`claim_draft_adoption_origin`] first.
//!
//! # Stored request and output
//!
//! Under `EvidenceUsed.purpose = CLAIM_DRAFT_PROPOSAL_PURPOSE`, with
//! `command_id` of the provenance as the proposal id:
//!
//! * the question content is a [`ClaimDraftRequest`]: the exact material pins
//!   (id and version) the provider received, sorted by material id, which is
//!   also the frame order, selected-but-uncited ones included;
//! * the answer content is a [`ClaimDraftOutput`]: the normalized claim text,
//!   the located citations (exact version, UTF-8 byte range, excerpt), the
//!   same pins as `inputs`, and the perspective omissions at capture;
//! * `used_content` holds the body reference of every pin.
//!
//! Impact tracking reads the pins from the request, so a later revision,
//! withdrawal or access loss of any pinned material marks the draft.

use super::data_processing::{MODEL_PROVIDER, MODEL_PURPOSE};
use std::collections::BTreeSet;

use super::access::AccessService;
use super::ai_session::{
    decode_result, map_commit, principal_id, record, record_with_id, AiSessionCommandError,
    AiSessionModelPorts, AiSessionResult,
};
use super::context_assembler::{
    missing_perspective_counts, ClaimDraftInput, ClaimDraftSource, ContextAssembler,
    CLAIM_DRAFT_ASSEMBLY_VERSION,
};
use super::model_admission::{call_model, charged, ModelCallSlot};
use super::workbench::{Fold, MaterialRefs, WorkbenchError};
use crate::{
    ports::{
        AccessReadPort, AiSessionReadPort, CommitBatch, ContentWrite, ExpectedStreamVersion,
        IdempotencyKey, IdempotencyRecord, JobProgress, ModelRequest, TopicSnapshotGuard,
    },
    ActorKind, AiSessionView, AskQuestion, ContentRef, DataProcessingApprovalSet, DomainEvent,
    MaterialCitation, MissingPerspective, PartialPerspective, Principal, Uuid, WorkbenchSnapshot,
};
use ideapot_domain::ai_session::{
    budget_block, BudgetBlock, ModelCallKind, CLAIM_DRAFT_PROPOSAL_PURPOSE,
};
use ideapot_domain::source::MaterialAudience;
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    AiStaleReasonWire, ClaimDraftCitationWire, ClaimDraftProposalWire, JobKindWire,
    MaterialCitationWire, MessageCodeWire, PerspectiveOmissionsWire, ProgressStageWire,
    ProposalStatusWire, RefusalFieldWire,
};
use serde::{Deserialize, Serialize};

/// Most materials one draft may select.
const MAX_MATERIALS: usize = 8;
/// Longest claim text, in characters.
const MAX_BODY_CHARS: usize = 4000;
/// Most citations one draft may carry.
const MAX_CITATIONS: usize = 8;

/// One claim draft request as the owner made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestClaimDraftRequest<'a> {
    pub session_id: Uuid,
    pub command_id: Uuid,
    pub materials: Vec<MaterialCitationWire>,
    pub model_id: &'a str,
    pub input_budget: Option<u32>,
    /// The screen language, read when the command first runs; never part of
    /// the command's digest.
    pub answer_language: crate::AnswerLanguage,
}

/// Stored question content of a claim draft: the pins the provider received.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimDraftRequest {
    pub materials: Vec<MaterialCitation>,
}

/// One citation after the server located its excerpt in the exact version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimDraftStoredCitation {
    pub material_id: Uuid,
    pub version: u64,
    pub start_byte: u64,
    pub end_byte: u64,
    pub excerpt: String,
}

/// Stored answer content of a claim draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimDraftOutput {
    pub body: String,
    pub citations: Vec<ClaimDraftStoredCitation>,
    /// Every pin the provider received, cited or not.
    pub inputs: Vec<MaterialCitation>,
    pub partial_perspective: PartialPerspective,
}

fn request_digest(session_id: Uuid, pins: &[MaterialCitation]) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(b"claim-draft-v1");
    digest.update(session_id.as_bytes());
    for pin in pins {
        digest.update(pin.material_id.as_bytes());
        digest.update(pin.version.to_be_bytes());
    }
    digest.finalize().into()
}

/// The selection sorted by material id (the frame order): nonempty, bounded,
/// each material once, each version nonzero.
fn normalize_pins(
    materials: Vec<MaterialCitationWire>,
) -> Result<Vec<MaterialCitation>, AiSessionCommandError> {
    if materials.is_empty() {
        return Err(AiSessionCommandError::Invalid(MessageCodeWire::Choose {
            field: RefusalFieldWire::DraftMaterials,
        }));
    }
    if materials.len() > MAX_MATERIALS {
        return Err(AiSessionCommandError::Invalid(
            MessageCodeWire::TooManyDraftMaterials,
        ));
    }
    let mut pins: Vec<MaterialCitation> = materials
        .into_iter()
        .map(|pin| MaterialCitation {
            material_id: pin.material_id,
            version: pin.version,
        })
        .collect();
    pins.sort_unstable_by_key(|pin| pin.material_id);
    if pins
        .windows(2)
        .any(|pair| pair[0].material_id == pair[1].material_id)
    {
        return Err(AiSessionCommandError::Invalid(
            MessageCodeWire::DuplicateDraftMaterial,
        ));
    }
    if pins.iter().any(|pin| pin.version == 0) {
        return Err(AiSessionCommandError::Invalid(MessageCodeWire::Choose {
            field: RefusalFieldWire::DraftMaterials,
        }));
    }
    Ok(pins)
}

/// One pin judged against a snapshot as the owner may read it: the material
/// is in this topic, readable, usable as AI input (confirmed, available, not
/// online) and still at the pinned version. A missing and an unreadable
/// material are the same `NotFound`.
fn judge_source<'f>(
    owner: Uuid,
    snapshot: &WorkbenchSnapshot,
    fold: &'f Fold,
    pin: &MaterialCitation,
    topic_id: Uuid,
) -> Result<&'f MaterialRefs, AiSessionCommandError> {
    let material = fold
        .materials
        .get(&pin.material_id)
        .filter(|material| {
            material.registration.topic_id == topic_id
                && AccessService::<dyn AccessReadPort>::material_visible(
                    owner,
                    snapshot,
                    &material.registration,
                )
        })
        .ok_or(AiSessionCommandError::NotFound)?;
    if material.ai_excluded() {
        return Err(AiSessionCommandError::Denied);
    }
    if material.version != pin.version {
        return Err(AiSessionCommandError::Conflict);
    }
    Ok(material)
}

/// Every pin judged by [`judge_source`], in order.
fn judge_sources<'f>(
    owner: Uuid,
    snapshot: &WorkbenchSnapshot,
    fold: &'f Fold,
    pins: &[MaterialCitation],
    topic_id: Uuid,
) -> Result<Vec<&'f MaterialRefs>, AiSessionCommandError> {
    pins.iter()
        .map(|pin| judge_source(owner, snapshot, fold, pin, topic_id))
        .collect()
}

/// Whether every pin still passes [`judge_source`], without collecting.
fn sources_usable(
    owner: Uuid,
    snapshot: &WorkbenchSnapshot,
    fold: &Fold,
    pins: &[MaterialCitation],
    topic_id: Uuid,
) -> bool {
    pins.iter()
        .all(|pin| judge_source(owner, snapshot, fold, pin, topic_id).is_ok())
}

/// The event that recorded each pinned version (`MaterialRegistered` for
/// version 1, else the matching `MaterialRevised`), found in one pass over the
/// snapshot the pins were judged on, in pin order.
fn pin_events(
    snapshot: &WorkbenchSnapshot,
    pins: &[MaterialCitation],
) -> Result<Vec<ideapot_kernel::hashchain::EventId>, AiSessionCommandError> {
    let mut found: Vec<Option<ideapot_kernel::hashchain::EventId>> = vec![None; pins.len()];
    for recorded in &snapshot.events {
        let (material_id, version) = match &recorded.event {
            DomainEvent::MaterialRegistered(event) => (event.material_id, 1),
            DomainEvent::MaterialRevised(event) => (event.material_id, event.version),
            _ => continue,
        };
        for (slot, pin) in found.iter_mut().zip(pins) {
            if pin.material_id == material_id && pin.version == version {
                *slot = Some(recorded.header.event_id);
            }
        }
    }
    found
        .into_iter()
        .map(|event| event.ok_or(AiSessionCommandError::Storage))
        .collect()
}

/// Stored multi-line text: `\r\n` and a lone `\r` become `\n`, tabs become
/// spaces, then the text is trimmed. `None` when any other control character
/// remains, or the text is empty or too long.
fn claim_text(text: &str) -> Option<String> {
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
    (!trimmed.is_empty() && trimmed.chars().count() <= MAX_BODY_CHARS).then(|| trimmed.to_owned())
}

/// Runs the owner's claim draft. The person check precedes every read;
/// ownership and topic access are judged before an idempotent replay is
/// served; budget, processing approval and the atomic commit mirror
/// `ask_question`. Access, approval and every pin are rechecked right before
/// the provider call and again before the commit, which guards the session
/// and every selected material (and share) stream.
pub async fn suggest_claim_draft_with_progress(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    request: SuggestClaimDraftRequest<'_>,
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
    let SuggestClaimDraftRequest {
        session_id,
        command_id,
        materials,
        model_id,
        input_budget,
        answer_language,
    } = request;
    let owner = principal_id(principal)?;
    if principal.actor.kind != ActorKind::Human {
        return Err(AiSessionCommandError::Invalid(
            MessageCodeWire::PersonRequired,
        ));
    }
    let pins = normalize_pins(materials)?;
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "ClaimDraftProposal".into(),
        scope_marker: session_id.to_string(),
        key: command_id,
    };
    let digest = request_digest(session_id, &pins);
    // The admission is its own idempotent command under the same client id.
    let call_key = IdempotencyKey {
        command_type: "ClaimDraftProposalModelCall".into(),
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
    let topic_access = AccessService::<dyn AccessReadPort>::session_decision(
        owner,
        &topic_snapshot,
        session_state.owner_id,
    );
    if !topic_access.allowed {
        return Err(AiSessionCommandError::NotFound);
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
    super::model_admission::ensure_not_admitted(commit, &call_key, digest).await?;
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
    if s1.access.facts.version != topic_snapshot.facts.version {
        return Err(AiSessionCommandError::Conflict);
    }
    let fold = Fold::from_snapshot(&s1);
    let selected = judge_sources(owner, &s1, &fold, &pins, topic_id)?;
    progress
        .entered(
            JobKindWire::ClaimDraftProposal,
            ProgressStageWire::ContextAssembly,
        )
        .await;

    let mut bodies = Vec::with_capacity(selected.len());
    for material in &selected {
        bodies.push(
            content
                .get(&material.body)
                .await
                .map_err(map_commit)?
                .ok_or(AiSessionCommandError::Storage)?,
        );
    }
    let selected_ids: Vec<Uuid> = pins.iter().map(|pin| pin.material_id).collect();
    let context_versions =
        ContextAssembler::context_stream_versions_with_fold(&s1, &fold, owner, &selected_ids);
    let events = pin_events(&s1, &pins)?;
    let sources: Vec<ClaimDraftSource<'_>> = pins
        .iter()
        .zip(&selected)
        .zip(&bodies)
        .zip(events)
        .map(|(((pin, material), body), event_id)| ClaimDraftSource {
            material: pin.clone(),
            topic_id: material.registration.topic_id,
            body_ref: material.body.clone(),
            event_id,
            body,
        })
        .collect();
    let mut assembled = ContextAssembler::claim_draft(ClaimDraftInput {
        sources: &sources,
        input_budget,
        approval: &approval,
        model_id,
    })?;
    drop(sources);
    let omitted_perspectives =
        ContextAssembler::omitted_perspectives(&s1, owner, &fold, &assembled.context);

    // Report the model wait before the last checks, never between them and
    // the provider call (see `ask_question_with_progress`).
    progress
        .entered(
            JobKindWire::ClaimDraftProposal,
            ProgressStageWire::ModelWait,
        )
        .await;
    // Re-check (AD-8, AD-11) right before the provider call.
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
        &selected_ids,
    ) != context_versions
        || !sources_usable(owner, &before_model, &before_fold, &pins, topic_id)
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
    let (admission, answer) = call_model(
        ports,
        principal,
        ModelCallSlot {
            key: &call_key,
            request_digest: digest,
            state: &view.state,
            session_version: view.version,
            kind: ModelCallKind::ClaimDraftProposal,
            run_id: None,
            // Only a changed approval conflicts; the selected material and
            // share streams are pinned by version.
            guard: TopicSnapshotGuard::approval_only(
                topic_id,
                MODEL_PROVIDER,
                MODEL_PURPOSE,
                approval_position,
            ),
            expected_versions: expected_versions(&context_versions),
            before_admission: Vec::new(),
        },
        ModelRequest {
            model_id: model_id.to_owned(),
            instructions: super::context_assembler::with_answer_language(
                std::mem::take(&mut assembled.context.instructions),
                answer_language,
            ),
            data: std::mem::take(&mut assembled.context.data),
            purpose: CLAIM_DRAFT_PROPOSAL_PURPOSE.to_owned(),
            topic_id,
        },
    )
    .await?;

    // The call is charged: every failure from here on keeps the debit.
    async {
        progress
            .entered(
                JobKindWire::ClaimDraftProposal,
                ProgressStageWire::Recording,
            )
            .await;

        // The draft stored is the one every snapshot agrees on.
        let s2 = workbench
            .workbench_snapshot(topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Conflict)?;
        let s2_fold = Fold::from_snapshot(&s2);
        if ContextAssembler::context_stream_versions_with_fold(&s2, &s2_fold, owner, &selected_ids)
            != context_versions
            || !sources_usable(owner, &s2, &s2_fold, &pins, topic_id)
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
        let (output_state, output_version) = reader
            .session_facts(session_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;

        let proposal = answer
            .claim_draft
            .ok_or(AiSessionCommandError::InvalidModelResponse)?;
        let body = claim_text(&proposal.body).ok_or(AiSessionCommandError::InvalidModelResponse)?;
        if proposal.citations.is_empty() || proposal.citations.len() > MAX_CITATIONS {
            return Err(AiSessionCommandError::InvalidModelResponse);
        }
        let mut citations: Vec<ClaimDraftStoredCitation> =
            Vec::with_capacity(proposal.citations.len());
        for cited in &proposal.citations {
            let located = assembled
                .locate(&bodies, cited.source, &cited.excerpt)
                .ok_or(AiSessionCommandError::InvalidModelResponse)?;
            let stored = ClaimDraftStoredCitation {
                material_id: located.material.material_id,
                version: located.material.version,
                start_byte: located.start_byte,
                end_byte: located.end_byte,
                excerpt: located.excerpt,
            };
            if !citations.contains(&stored) {
                citations.push(stored);
            }
        }
        let output = serde_json::to_string(&ClaimDraftOutput {
            body,
            citations,
            inputs: assembled.inputs(),
            partial_perspective: PartialPerspective {
                input_budget: Some(input_budget),
                missing: omitted_perspectives,
            },
        })
        .map_err(|_| AiSessionCommandError::InvalidModelResponse)?;
        let request_body = serde_json::to_string(&ClaimDraftRequest {
            materials: assembled.inputs(),
        })
        .map_err(|_| AiSessionCommandError::Storage)?;
        let request_ref = ContentRef {
            content_id: ids.next_uuid(),
            version: 1,
        };
        let answer_ref = ContentRef {
            content_id: ids.next_uuid(),
            version: 1,
        };
        let question_event_id = ids.next_event_id();
        let context = assembled.context;
        let command = AskQuestion {
            session_id,
            owner_id: owner,
            question: request_ref.clone(),
            answer: answer_ref.clone(),
            used_content: context.used_content,
            used_event_ids: context.used_event_ids,
            model_id: model_id.to_owned(),
            assembly_version: CLAIM_DRAFT_ASSEMBLY_VERSION.to_owned(),
            authorization_position: i64::try_from(
                topic_access.authorization_position.max(approval_position),
            )
            .map_err(|_| AiSessionCommandError::Storage)?,
            excluded_count: context.excluded_count,
            excluded_reason: context.excluded_reason,
            facilitation_mode: None,
        };
        let events =
            ideapot_domain::ai_session::decide_claim_draft(&output_state, command, &admission)
                .map_err(|_| AiSessionCommandError::Denied)?;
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
            remaining: output_state
                .question_limit
                .saturating_sub(output_state.questions_used),
            answer: None,
            facilitation_mode: None,
            cursor: String::new(),
        };
        let result_bytes =
            serde_json::to_vec(&result).map_err(|_| AiSessionCommandError::Storage)?;
        let mut versions = expected_versions(&context_versions);
        versions.push(ExpectedStreamVersion {
            stream_id: session_id,
            version: output_version,
        });
        let receipt = commit
            .commit(CommitBatch {
                // Like a share summary: the selected material and share
                // streams are guarded by version, so only changes to what the
                // draft read conflict, never unrelated topic activity; a
                // changed approval conflicts too.
                topic_guard: Some(TopicSnapshotGuard::approval_only(
                    topic_id,
                    MODEL_PROVIDER,
                    MODEL_PURPOSE,
                    result_approval_position,
                )),
                expected_versions: versions,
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
    .await
    .map_err(charged)
}

/// The pinned context streams as commit expectations.
fn expected_versions<'a>(
    versions: impl IntoIterator<Item = (&'a Uuid, &'a u64)>,
) -> Vec<ExpectedStreamVersion> {
    versions
        .into_iter()
        .map(|(stream_id, version)| ExpectedStreamVersion {
            stream_id: *stream_id,
            version: *version,
        })
        .collect()
}

/// Whether the draft's source was revoked from the viewer: a pinned material
/// the viewer can no longer read, one withdrawn or lost, or an impact reason
/// saying so. A revoked draft keeps no protected text.
fn source_revoked(
    inputs: &[MaterialCitation],
    allowed: &BTreeSet<Uuid>,
    fold: &Fold,
    stale: &[AiStaleReasonWire],
) -> bool {
    stale.iter().any(|reason| {
        matches!(
            reason,
            AiStaleReasonWire::SourceWithdrawn
                | AiStaleReasonWire::OriginalLocationUnavailable
                | AiStaleReasonWire::SourceDeletionRequested
        )
    }) || inputs.iter().any(|pin| {
        !allowed.contains(&pin.material_id)
            || fold
                .materials
                .get(&pin.material_id)
                .is_none_or(MaterialRefs::unavailable)
    })
}

/// Presents the owner's stored drafts from the snapshot they already took, in
/// ledger order. A revoked draft keeps only its handle and status: its text,
/// citations, input count and omissions are dropped before serialization and
/// no material id of it is carried.
pub fn present_claim_drafts(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    view: &AiSessionView,
    impact: &super::ai_impact::AiImpact,
) -> Result<Vec<ClaimDraftProposalWire>, AiSessionCommandError> {
    if view.claim_drafts.is_empty() || view.state.owner_id != viewer {
        return Ok(Vec::new());
    }
    let fold = Fold::from_snapshot(snapshot);
    let allowed = super::workbench::allowed_materials(viewer, snapshot, &fold);
    // Built once, and only when a stored draft captured omissions.
    let mut readable: Option<super::context_assembler::ReadableTargets> = None;
    view.claim_drafts
        .iter()
        .map(|turn| {
            let proposal_id = turn
                .provenance
                .as_ref()
                .ok_or(AiSessionCommandError::Storage)?
                .command_id;
            // Made from an original whose deletion was requested: revoked,
            // and its stored text may already be erased, so it is not read.
            if impact.withholds(turn.answer_ref.content_id) {
                return Ok(ClaimDraftProposalWire {
                    proposal_id,
                    status: ProposalStatusWire::Revoked,
                    text: None,
                    citations: Vec::new(),
                    inputs_used: 0,
                    perspective_omissions: None,
                    topic_recordable: false,
                });
            }
            let output: ClaimDraftOutput =
                serde_json::from_str(&turn.answer).map_err(|_| AiSessionCommandError::Storage)?;
            let stale = impact.stale(turn.answer_ref.content_id);
            if source_revoked(&output.inputs, &allowed, &fold, &stale) {
                return Ok(ClaimDraftProposalWire {
                    proposal_id,
                    status: ProposalStatusWire::Revoked,
                    text: None,
                    citations: Vec::new(),
                    inputs_used: 0,
                    perspective_omissions: None,
                    topic_recordable: false,
                });
            }
            let captured = output.partial_perspective;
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
            let topic_recordable = output.inputs.iter().all(|pin| {
                fold.materials
                    .get(&pin.material_id)
                    .is_some_and(|material| {
                        material.registration.audience == MaterialAudience::TopicMembers
                            && material.registration.topic_id == snapshot.access.facts.topic_id
                    })
            });
            Ok(ClaimDraftProposalWire {
                proposal_id,
                status: if stale.is_empty() {
                    ProposalStatusWire::Current
                } else {
                    ProposalStatusWire::Stale
                },
                text: Some(output.body),
                citations: output
                    .citations
                    .into_iter()
                    .map(|citation| ClaimDraftCitationWire {
                        material: MaterialCitationWire {
                            material_id: citation.material_id,
                            version: citation.version,
                        },
                        start_byte: citation.start_byte,
                        end_byte: citation.end_byte,
                        excerpt: citation.excerpt,
                    })
                    .collect(),
                inputs_used: u32::try_from(output.inputs.len())
                    .map_err(|_| AiSessionCommandError::Storage)?,
                perspective_omissions,
                topic_recordable,
            })
        })
        .collect()
}

/// What adopting one draft into a topic-wide claim needs, judged now for the
/// session owner: the private output to link as the claim's origin and the
/// stream versions the adopting commit must guard (the session and every
/// material the provider received, cited or not).
///
/// Owner metadata authorizes before any private content is read; a session
/// that is not the viewer's, another topic's or without that draft is a plain
/// `NotFound`. A draft whose source was revoked is `NotFound` as well; a stale
/// one or one that used a material not every topic member can read is refused
/// with its reason. Citations the human later edits on the claim never
/// influence this check.
pub(crate) async fn claim_draft_adoption_origin(
    session_reader: &dyn AiSessionReadPort,
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    fold: &Fold,
    session_id: Uuid,
    proposal_id: Uuid,
) -> Result<(ContentRef, Vec<(Uuid, u64)>), WorkbenchError> {
    let (state, _) = session_reader
        .session_facts(session_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if state.owner_id != viewer
        || state.topic_id != snapshot.access.facts.topic_id
        || !AccessService::<dyn AccessReadPort>::session_decision(
            viewer,
            &snapshot.access,
            state.owner_id,
        )
        .allowed
    {
        return Err(WorkbenchError::NotFound);
    }
    let view = session_reader
        .session_content(session_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    let turn = view
        .claim_drafts
        .iter()
        .find(|turn| {
            turn.provenance.as_ref().is_some_and(|provenance| {
                provenance.command_id == proposal_id
                    && provenance.purpose == CLAIM_DRAFT_PROPOSAL_PURPOSE
            })
        })
        .ok_or(WorkbenchError::NotFound)?;
    let impact = super::ai_impact::AiImpact::evaluate(viewer, snapshot, &view);
    // Made from an original whose deletion was requested: gone for the
    // member, and its stored text may already be erased, so it is not read.
    if impact.withholds(turn.answer_ref.content_id) {
        return Err(WorkbenchError::NotFound);
    }
    let output: ClaimDraftOutput =
        serde_json::from_str(&turn.answer).map_err(|_| WorkbenchError::Unavailable)?;
    if output.inputs.is_empty() {
        return Err(WorkbenchError::Unavailable);
    }
    let stale = impact.stale(turn.answer_ref.content_id);
    let allowed = super::workbench::allowed_materials(viewer, snapshot, fold);
    if source_revoked(&output.inputs, &allowed, fold, &stale) {
        return Err(WorkbenchError::NotFound);
    }
    if !stale.is_empty() {
        return Err(WorkbenchError::Invalid(MessageCodeWire::EvidenceChanged));
    }
    let mut versions = vec![(session_id, view.version)];
    for pin in &output.inputs {
        let material = fold
            .materials
            .get(&pin.material_id)
            .ok_or(WorkbenchError::NotFound)?;
        if material.ai_excluded() || material.version != pin.version {
            return Err(WorkbenchError::Invalid(MessageCodeWire::EvidenceChanged));
        }
        if material.registration.audience != MaterialAudience::TopicMembers
            || material.registration.topic_id != snapshot.access.facts.topic_id
        {
            return Err(WorkbenchError::Invalid(
                MessageCodeWire::DraftUsedPrivateMaterial,
            ));
        }
        versions.push((
            pin.material_id,
            fold.versions
                .get(&pin.material_id)
                .copied()
                .unwrap_or_default(),
        ));
    }
    versions.sort_unstable();
    versions.dedup();
    Ok((turn.answer_ref.clone(), versions))
}
