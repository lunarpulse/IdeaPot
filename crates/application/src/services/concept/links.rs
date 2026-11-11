// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The three link commands: link a meaning at its current version to a claim,
//! the decision wording, the official record or a client statement at the
//! version the member chose; correct the link as a whole with a reason;
//! retract it with a reason. A link records a person's context: it never
//! gives the target evidence, never changes a claim's state and writes
//! nothing to the claim, decision, official or relay streams.
//!
//! A command that chooses a target (record, correct) is judged on the one
//! snapshot against the target candidates of that snapshot and declares the
//! stream that owns the target and any cited source stream, with the
//! topic-wide snapshot guard, so a target that moved, a changed candidate set
//! or an access change between the judgement and the commit is a `Conflict`.
//! A retraction chooses no candidate: it declares only the topic and concept
//! streams. Every command is replayed only after the member check.
use super::commands::{
    commit_judged, concept_error, new_content, resolved_with, stored_bytes, Judged,
};
use super::digest::{correct_link_digest, record_link_digest, retract_link_digest};
use super::relations::domain_end;
use super::sources::check_choices;
use super::targets::{check_choice, Targets, VisibleLinks};
use super::{
    fold_concepts, optional_block, CorrectLinkRequest, LinkReceipt, RecordLinkRequest,
    RetractLinkRequest, CHANGE_REASON_MESSAGES, CONDITION_MESSAGES, CORRECT_LINK, RECORD_LINK,
    RELATION_NOT_HUMAN, RETRACT_LINK, SERVICE,
};
use crate::services::client_relay::fold_client_relay;
use crate::services::observe;
use crate::services::topic_command::{
    member_snapshot, person, raw_block, topic_command_key, TopicCommandPorts,
};
use crate::services::workbench::{Fold, WorkbenchError};
use crate::{ContentWrite, IdempotencyKey, Principal, WorkbenchSnapshot};
use ideapot_domain::concept::{
    self, ConceptEvent, ConceptState, CorrectLink, RecordLink, RetractLink,
};
use ideapot_wire::{CONCEPT_CONDITION_MAX_CHARS, CONCEPT_REASON_MAX_CHARS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What the idempotency receipt stores; the cursor comes from the commit.
#[derive(Serialize, Deserialize)]
struct StoredLink {
    version: u64,
}

fn receipt(bytes: &[u8], cursor_tokens: Vec<String>) -> Result<LinkReceipt, WorkbenchError> {
    let stored: StoredLink =
        serde_json::from_slice(bytes).map_err(|_| WorkbenchError::Unavailable)?;
    let cursor = cursor_tokens
        .into_iter()
        .last()
        .ok_or(WorkbenchError::Unavailable)?;
    Ok(LinkReceipt {
        version: stored.version,
        cursor,
    })
}

async fn finish(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    key: IdempotencyKey,
    digest: [u8; 32],
    snapshot: &WorkbenchSnapshot,
    state: &ConceptState,
    judged: Judged,
) -> Result<(LinkReceipt, bool), WorkbenchError> {
    let committed = commit_judged(ports, principal, key, digest, snapshot, state, judged).await?;
    Ok((
        receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Links a meaning at its current version to a target at the version the
/// member chose, with an optional condition and the chosen sources.
pub async fn record_link(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordLinkRequest,
) -> Result<LinkReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        RECORD_LINK,
        topic_id,
        record_inner(ports, principal, request),
    )
    .await
}

async fn record_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordLinkRequest,
) -> Result<(LinkReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, RELATION_NOT_HUMAN)?;
    let condition = optional_block(
        &request.condition,
        CONCEPT_CONDITION_MAX_CHARS,
        CONDITION_MESSAGES,
    )?;
    check_choices(&request.sources)?;
    check_choice(&request.target)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, RECORD_LINK, topic_id, request.command_id);
    let digest = record_link_digest(&request, condition.as_deref());
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    let facts = &snapshot.access.facts;
    let state = fold_concepts(&snapshot)?;
    let fold = Fold::from_snapshot(&snapshot);
    let relay = fold_client_relay(&snapshot)?;
    let targets = Targets::of(&snapshot, &fold, &relay)?;
    let (target, target_stream, target_version) =
        targets.resolve(&fold, &request.target, request.target_snapshot)?;
    let chosen = resolved_with(
        &snapshot,
        &fold,
        &relay,
        principal_id,
        request.candidate_snapshot,
        &request.sources,
    )?;
    let mut cited = chosen.streams;
    cited.insert(target_stream, target_version);
    let mut writes: Vec<ContentWrite> = Vec::with_capacity(1);
    let condition_ref = condition
        .as_deref()
        .map(|text| new_content(ports, text, &mut writes));
    let recorded = concept::decide_record_link(
        &state,
        facts,
        RecordLink {
            topic_id,
            author: principal_id,
            topic_version: facts.version,
            link_id: ports.ids.next_uuid(),
            meaning: domain_end(&request.meaning),
            target,
            condition: condition_ref,
            sources: chosen.sources,
        },
    )
    .map_err(concept_error)?;
    let stored = StoredLink { version: 1 };
    finish(
        ports,
        principal,
        key,
        digest,
        &snapshot,
        &state,
        Judged {
            event: ConceptEvent::MeaningLinkRecorded(recorded),
            content_writes: writes,
            result: stored_bytes(&stored)?,
            guarded: true,
            cited,
        },
    )
    .await
}

/// Corrects one link of the member's `link_snapshot` read as its next version
/// with a whole new value, a reason and the whole new source list. Any
/// current member may; the earlier versions, their authors and sources stay.
pub async fn correct_link(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: CorrectLinkRequest,
) -> Result<LinkReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        CORRECT_LINK,
        topic_id,
        correct_inner(ports, principal, request),
    )
    .await
}

async fn correct_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: CorrectLinkRequest,
) -> Result<(LinkReceipt, bool), WorkbenchError> {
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
    check_choice(&request.target)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, CORRECT_LINK, topic_id, request.command_id);
    let digest = correct_link_digest(&request, condition.as_deref(), &reason);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    let facts = &snapshot.access.facts;
    let state = fold_concepts(&snapshot)?;
    let fold = Fold::from_snapshot(&snapshot);
    let relay = fold_client_relay(&snapshot)?;
    let targets = Targets::of(&snapshot, &fold, &relay)?;
    let visible = VisibleLinks::of(&state, &targets)?;
    let record = visible.resolve(request.link, request.link_snapshot)?;
    let (target, target_stream, target_version) =
        targets.resolve(&fold, &request.target, request.target_snapshot)?;
    let chosen = resolved_with(
        &snapshot,
        &fold,
        &relay,
        principal_id,
        request.candidate_snapshot,
        &request.sources,
    )?;
    let mut cited = chosen.streams;
    cited.insert(target_stream, target_version);
    let mut writes: Vec<ContentWrite> = Vec::with_capacity(2);
    let condition_ref = condition
        .as_deref()
        .map(|text| new_content(ports, text, &mut writes));
    let reason_ref = new_content(ports, &reason, &mut writes);
    let corrected = concept::decide_correct_link(
        &state,
        facts,
        CorrectLink {
            topic_id,
            author: principal_id,
            topic_version: facts.version,
            link_id: record.link_id,
            previous_version: request.version,
            meaning: domain_end(&request.meaning),
            target,
            condition: condition_ref,
            reason: reason_ref,
            sources: chosen.sources,
        },
    )
    .map_err(concept_error)?;
    let stored = StoredLink {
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
            event: ConceptEvent::MeaningLinkCorrected(corrected),
            content_writes: writes,
            result: stored_bytes(&stored)?,
            guarded: true,
            cited,
        },
    )
    .await
}

/// Retracts one link of the member's `link_snapshot` read at the version the
/// member read, with a reason. A retraction chooses no candidate and
/// re-discloses nothing: it declares only the topic and concept streams, and
/// a link the viewer may not see is refused with the same sentence as a link
/// that does not exist.
pub async fn retract_link(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RetractLinkRequest,
) -> Result<LinkReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        RETRACT_LINK,
        topic_id,
        retract_inner(ports, principal, request),
    )
    .await
}

async fn retract_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RetractLinkRequest,
) -> Result<(LinkReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, RELATION_NOT_HUMAN)?;
    let reason = raw_block(
        &request.reason,
        CONCEPT_REASON_MAX_CHARS,
        CHANGE_REASON_MESSAGES,
    )
    .map(str::to_owned)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, RETRACT_LINK, topic_id, request.command_id);
    let digest = retract_link_digest(&request, &reason);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    let facts = &snapshot.access.facts;
    let state = fold_concepts(&snapshot)?;
    let fold = Fold::from_snapshot(&snapshot);
    let relay = fold_client_relay(&snapshot)?;
    let targets = Targets::of(&snapshot, &fold, &relay)?;
    let visible = VisibleLinks::of(&state, &targets)?;
    let record = visible.resolve(request.link, request.link_snapshot)?;
    let mut writes: Vec<ContentWrite> = Vec::with_capacity(1);
    let reason_ref = new_content(ports, &reason, &mut writes);
    let retracted = concept::decide_retract_link(
        &state,
        facts,
        RetractLink {
            topic_id,
            author: principal_id,
            topic_version: facts.version,
            link_id: record.link_id,
            previous_version: request.version,
            reason: reason_ref,
        },
    )
    .map_err(concept_error)?;
    let stored = StoredLink {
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
            event: ConceptEvent::MeaningLinkRetracted(retracted),
            content_writes: writes,
            result: stored_bytes(&stored)?,
            guarded: false,
            cited: BTreeMap::new(),
        },
    )
    .await
}
