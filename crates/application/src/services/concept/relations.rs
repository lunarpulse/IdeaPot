// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The three relation commands: record a directed relation between two
//! meanings at their current versions, correct it as a whole with a reason,
//! retract it with a reason. The order, declarations and guard follow the
//! meaning commands: person, raw text checks, source list shape, member
//! snapshot, idempotent replay, then the judgement on that one snapshot. A
//! command that chooses sources declares the cited streams and holds the
//! topic-wide snapshot guard; one without sources, and a retraction, declare
//! only the topic and concept streams.
use super::commands::{commit_judged, concept_error, new_content, resolved, stored_bytes, Judged};
use super::digest::{correct_relation_digest, record_relation_digest, retract_relation_digest};
use super::sources::check_choices;
use super::{
    fold_concepts, optional_block, CorrectRelationRequest, RecordRelationRequest, RelationReceipt,
    RetractRelationRequest, CHANGE_REASON_MESSAGES, CONDITION_MESSAGES, CORRECT_RELATION,
    RECORD_RELATION, RELATION_NOT_HUMAN, RETRACT_RELATION, SERVICE,
};
use crate::services::observe;
use crate::services::topic_command::{
    member_snapshot, person, raw_block, topic_command_key, TopicCommandPorts,
};
use crate::services::workbench::WorkbenchError;
use crate::{ContentWrite, Principal};
use ideapot_domain::concept::{
    self, ConceptEvent, CorrectRelation, MeaningEnd, RecordRelation, RelationType, RetractRelation,
};
use ideapot_wire::{
    MeaningEndWire, RelationTypeWire, CONCEPT_CONDITION_MAX_CHARS, CONCEPT_REASON_MAX_CHARS,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What the idempotency receipt stores; the cursor comes from the commit.
#[derive(Serialize, Deserialize)]
struct StoredRelation {
    relation: u64,
    version: u64,
}

fn receipt(bytes: &[u8], cursor_tokens: Vec<String>) -> Result<RelationReceipt, WorkbenchError> {
    let stored: StoredRelation =
        serde_json::from_slice(bytes).map_err(|_| WorkbenchError::Unavailable)?;
    let cursor = cursor_tokens
        .into_iter()
        .last()
        .ok_or(WorkbenchError::Unavailable)?;
    Ok(RelationReceipt {
        relation: stored.relation,
        version: stored.version,
        cursor,
    })
}

pub(super) fn domain_end(end: &MeaningEndWire) -> MeaningEnd {
    MeaningEnd {
        concept: end.concept,
        meaning: end.meaning,
        version: end.version,
    }
}

fn domain_type(relation_type: RelationTypeWire) -> RelationType {
    match relation_type {
        RelationTypeWire::DependsOn => RelationType::DependsOn,
        RelationTypeWire::Disputes => RelationType::Disputes,
        RelationTypeWire::RelatedTo => RelationType::RelatedTo,
    }
}

/// Records a directed relation between two meanings at their current
/// versions, with an optional condition and the chosen sources. A condition
/// is context a person wrote, never a fact; an empty one is no condition.
pub async fn record_relation(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordRelationRequest,
) -> Result<RelationReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        RECORD_RELATION,
        topic_id,
        record_inner(ports, principal, request),
    )
    .await
}

async fn record_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordRelationRequest,
) -> Result<(RelationReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, RELATION_NOT_HUMAN)?;
    let condition = optional_block(
        &request.condition,
        CONCEPT_CONDITION_MAX_CHARS,
        CONDITION_MESSAGES,
    )?;
    check_choices(&request.sources)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, RECORD_RELATION, topic_id, request.command_id);
    let digest = record_relation_digest(&request, condition.as_deref());
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    let facts = &snapshot.access.facts;
    let state = fold_concepts(&snapshot)?;
    let chosen = resolved(
        &snapshot,
        principal_id,
        request.candidate_snapshot,
        &request.sources,
    )?;
    let mut writes = Vec::with_capacity(1);
    let condition_ref = condition
        .as_deref()
        .map(|text| new_content(ports, text, &mut writes));
    let recorded = concept::decide_record_relation(
        &state,
        facts,
        RecordRelation {
            topic_id,
            author: principal_id,
            topic_version: facts.version,
            from: domain_end(&request.from),
            to: domain_end(&request.to),
            relation_type: domain_type(request.relation_type),
            condition: condition_ref,
            sources: chosen.sources,
        },
    )
    .map_err(concept_error)?;
    let stored = StoredRelation {
        relation: recorded.relation,
        version: 1,
    };
    finish(
        ports,
        principal,
        key,
        digest,
        &snapshot,
        &state,
        Judged {
            event: ConceptEvent::RelationRecorded(recorded),
            content_writes: writes,
            result: stored_bytes(&stored)?,
            guarded: !chosen.streams.is_empty(),
            cited: chosen.streams,
        },
    )
    .await
}

async fn finish(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    key: crate::IdempotencyKey,
    digest: [u8; 32],
    snapshot: &crate::WorkbenchSnapshot,
    state: &ideapot_domain::concept::ConceptState,
    judged: Judged,
) -> Result<(RelationReceipt, bool), WorkbenchError> {
    let committed = commit_judged(ports, principal, key, digest, snapshot, state, judged).await?;
    Ok((
        receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Corrects one relation as its next version with a whole new value, a reason
/// and the whole new source list. Any current member may, whoever recorded the
/// earlier version; the earlier versions, their authors and sources stay. A
/// `version` that is not the relation's current one, an end that is not its
/// meaning's current version, or a retracted relation is refused.
pub async fn correct_relation(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: CorrectRelationRequest,
) -> Result<RelationReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        CORRECT_RELATION,
        topic_id,
        correct_inner(ports, principal, request),
    )
    .await
}

async fn correct_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: CorrectRelationRequest,
) -> Result<(RelationReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, RELATION_NOT_HUMAN)?;
    let condition = optional_block(
        &request.condition,
        CONCEPT_CONDITION_MAX_CHARS,
        CONDITION_MESSAGES,
    )?;
    let reason = raw_block(
        &request.reason,
        CONCEPT_REASON_MAX_CHARS,
        CHANGE_REASON_MESSAGES,
    )
    .map(str::to_owned)?;
    check_choices(&request.sources)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, CORRECT_RELATION, topic_id, request.command_id);
    let digest = correct_relation_digest(&request, condition.as_deref(), &reason);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    let facts = &snapshot.access.facts;
    let state = fold_concepts(&snapshot)?;
    let chosen = resolved(
        &snapshot,
        principal_id,
        request.candidate_snapshot,
        &request.sources,
    )?;
    let mut writes: Vec<ContentWrite> = Vec::with_capacity(2);
    let condition_ref = condition
        .as_deref()
        .map(|text| new_content(ports, text, &mut writes));
    let reason_ref = new_content(ports, &reason, &mut writes);
    let corrected = concept::decide_correct_relation(
        &state,
        facts,
        CorrectRelation {
            topic_id,
            author: principal_id,
            topic_version: facts.version,
            relation: request.relation,
            previous_version: request.version,
            from: domain_end(&request.from),
            to: domain_end(&request.to),
            relation_type: domain_type(request.relation_type),
            condition: condition_ref,
            reason: reason_ref,
            sources: chosen.sources,
        },
    )
    .map_err(concept_error)?;
    let stored = StoredRelation {
        relation: corrected.relation,
        version: corrected.version,
    };
    finish(
        ports,
        principal,
        key,
        digest,
        &snapshot,
        &state,
        Judged {
            event: ConceptEvent::RelationCorrected(corrected),
            content_writes: writes,
            result: stored_bytes(&stored)?,
            guarded: !chosen.streams.is_empty(),
            cited: chosen.streams,
        },
    )
    .await
}

/// Retracts one relation at the version the member read, with a reason. The
/// relation and every version of it stay as history. A retraction chooses no
/// candidate, so it declares only the topic and concept streams and holds no
/// topic-wide guard.
pub async fn retract_relation(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RetractRelationRequest,
) -> Result<RelationReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        RETRACT_RELATION,
        topic_id,
        retract_inner(ports, principal, request),
    )
    .await
}

async fn retract_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RetractRelationRequest,
) -> Result<(RelationReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, RELATION_NOT_HUMAN)?;
    let reason = raw_block(
        &request.reason,
        CONCEPT_REASON_MAX_CHARS,
        CHANGE_REASON_MESSAGES,
    )
    .map(str::to_owned)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, RETRACT_RELATION, topic_id, request.command_id);
    let digest = retract_relation_digest(&request, &reason);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    let facts = &snapshot.access.facts;
    let state = fold_concepts(&snapshot)?;
    let mut writes: Vec<ContentWrite> = Vec::with_capacity(1);
    let reason_ref = new_content(ports, &reason, &mut writes);
    let retracted = concept::decide_retract_relation(
        &state,
        facts,
        RetractRelation {
            topic_id,
            author: principal_id,
            topic_version: facts.version,
            relation: request.relation,
            previous_version: request.version,
            reason: reason_ref,
        },
    )
    .map_err(concept_error)?;
    let stored = StoredRelation {
        relation: retracted.relation,
        version: retracted.previous_version,
    };
    finish(
        ports,
        principal,
        key,
        digest,
        &snapshot,
        &state,
        Judged {
            event: ConceptEvent::RelationRetracted(retracted),
            content_writes: writes,
            result: stored_bytes(&stored)?,
            guarded: false,
            cited: BTreeMap::new(),
        },
    )
    .await
}
