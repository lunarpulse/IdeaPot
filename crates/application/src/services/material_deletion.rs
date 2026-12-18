// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The request to delete the original of one material (directly entered text,
//! a file, an offline record, or a web, Git or Slack document). The request
//! never reaches the remote original: it is a fact about the local copies.
//!
//! One command writes one body-free `MaterialDeletionRequested` event. The
//! recovery effect is not written here: the commit port derives it from the
//! same batch (`effects_of`), so the event and its restriction record share
//! one cause and one decision.
//!
//! The order of judgments is part of the contract. A person is judged first
//! (a human who is a current topic member), then the material (visible to
//! them), then their right to ask (the registrant or a
//! persisted administrator of this workspace). Only after all of that is a
//! receipt or an earlier request looked at, so a refused caller learns
//! nothing about stored commands and writes nothing.

use std::collections::{BTreeMap, BTreeSet};

use ideapot_domain::source::{self, MaterialState, RequestMaterialDeletion};
use ideapot_domain::topic::TopicWorkbenchState;
use ideapot_kernel::hashchain::ActorKind;
use ideapot_wire::workbench::{WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire};

use super::workbench::{
    allowed_materials, commit_workbench_batch, request_digest, DeletionRefs, Fold, MaterialRefs,
    WorkbenchBatch, WorkbenchCommandPorts, WorkbenchError,
};
use crate::sharing_policy::workspace_policy_stream_id;
use crate::{
    AccessReadPort, AccessService, DomainEvent, IdempotencyKey, Principal, SharingAdministrators,
    Uuid, WorkbenchReadPort, WorkbenchSnapshot,
};

/// Everything the judgment established, read from one snapshot.
struct Authorized {
    snapshot: WorkbenchSnapshot,
    fold: Fold,
    /// Present only when the right to ask came from the administrator policy.
    administrators: Option<SharingAdministrators>,
}

/// Namespace of the cause ids a deletion request is given.
const CAUSE_NAMESPACE: Uuid = Uuid::from_u128(0x3d1a_7c52_9e04_4b6f_8a21_c0de_8100_0001);

/// The cause of a request is bound to the authenticated command that made it,
/// never drawn at random: a retry of the same command after a failed commit
/// decides again and must name the same cause, or the recovery record would
/// hold two unrelated causes for one logical request.
fn cause_event_id(principal_id: Uuid, command_id: Uuid, topic_id: Uuid, material_id: Uuid) -> Uuid {
    Uuid::new_v5(
        &CAUSE_NAMESPACE,
        format!("{principal_id}:{command_id}:{topic_id}:{material_id}").as_bytes(),
    )
}

/// The guard that serializes one material's deletion request with everything
/// that must not interleave with it (a revision upload reserving a key for
/// that material).
pub(super) fn deletion_guard_key(topic_id: Uuid, material_id: Uuid) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: Uuid::nil(),
        command_type: "MaterialDeletionRequest".into(),
        scope_marker: topic_id.to_string(),
        key: material_id,
    }
}

pub(super) async fn handle_material_deletion(
    ports: WorkbenchCommandPorts<'_>,
    principal: &Principal,
    request: WorkbenchCommandWire,
    command_type: &'static str,
) -> Result<(WorkbenchResultWire, bool), WorkbenchError> {
    let WorkbenchCommandPorts {
        commit,
        reads,
        access,
        ids,
        clock,
        ..
    } = ports;
    let WorkbenchActionWire::RequestMaterialDeletion { material_id } = &request.action else {
        return Err(WorkbenchError::NotFound);
    };
    let material_id = *material_id;
    let topic_id = request.topic_id;
    // Every refusal is the same `NotFound`: a missing topic or material, a
    // hidden one, one of another channel and one the person may not ask
    // about cannot be told apart.
    if principal.actor.kind != ActorKind::Human {
        return Err(WorkbenchError::NotFound);
    }
    let principal_id = principal
        .actor
        .id
        .parse::<Uuid>()
        .map_err(|_| WorkbenchError::NotFound)?;
    let digest = request_digest(&request)?;
    let key = IdempotencyKey {
        principal_id,
        command_type: command_type.into(),
        scope_marker: topic_id.to_string(),
        key: request.command_id,
    };
    Box::pin(authorize(
        reads.as_ref(),
        access.clone(),
        principal_id,
        topic_id,
        material_id,
    ))
    .await?;
    // Judged after the person, so a refused caller learns nothing, and before
    // anything is written: without a verified recovery record the restriction
    // could exist unrecorded. The refusal is the retryable class.
    if !commit.records_restrictions() {
        return Err(WorkbenchError::Unavailable);
    }
    // The one decision per material, and the only guard: requests under any
    // key queue here, so the key's receipt, the material's state and the
    // write are judged in one critical section. A second guard on the key
    // would be a nested acquisition, which starves a pool of one.
    let _material_guard = commit
        .acquire_command_guard(&deletion_guard_key(topic_id, material_id))
        .await?;
    let Authorized {
        snapshot,
        fold,
        administrators,
    } = Box::pin(authorize(
        reads.as_ref(),
        access.clone(),
        principal_id,
        topic_id,
        material_id,
    ))
    .await?;
    if let Some(receipt) = commit.lookup_idempotent(&key, digest).await? {
        return stored_result(receipt).map(|result| (result, true));
    }
    let refs = &fold.materials[&material_id];
    if let Some(first) = &refs.deletion {
        // Already in progress: the first request's result, never a second
        // write and never the first requester's identity. This key is bound
        // to that result, so reusing it for another material is a conflict.
        let result = if first.replayed {
            replayed_result(commit, material_id, first).await?
        } else {
            let receipt = Box::pin(first_receipt(
                commit,
                topic_id,
                material_id,
                command_type,
                first,
            ))
            .await?;
            stored_result(receipt)?
        };
        Box::pin(bind_key(commit, key, digest, &result)).await?;
        return Ok((result, true));
    }

    let mut state = MaterialState::default();
    for recorded in snapshot
        .events
        .iter()
        .filter(|recorded| recorded.header.stream_id == material_id)
    {
        source::evolve(&mut state, &recorded.event);
    }
    let event = source::decide_request_deletion(
        &state,
        RequestMaterialDeletion {
            material_id,
            topic_id,
            requested_by: principal_id,
        },
    )
    .map_err(|_| WorkbenchError::NotFound)?;
    // The request depends on membership, on the material stream and, when the
    // right came from the policy, on the policy stream: each is fenced at the
    // version this decision read.
    let mut expected = BTreeMap::from([
        (topic_id, snapshot.access.facts.version),
        (
            material_id,
            fold.versions.get(&material_id).copied().unwrap_or_default(),
        ),
    ]);
    if let Some(administrators) = &administrators {
        expected.insert(workspace_policy_stream_id(), administrators.version);
    }
    let receipt = Box::pin(commit_workbench_batch(WorkbenchBatch {
        commit,
        ids,
        clock,
        principal,
        principal_id,
        snapshot: &snapshot,
        fold: &fold,
        key,
        digest,
        expected,
        writes: Vec::new(),
        attachment_writes: Vec::new(),
        additional_events: Vec::new(),
        topic_state: TopicWorkbenchState::default(),
        source_event_id: cause_event_id(principal_id, request.command_id, topic_id, material_id),
        corrected_claim: None,
        objection_command: false,
        premise_graph: None,
        premise_claims: BTreeSet::new(),
        premise_source: None,
        target_id: material_id,
        event: DomainEvent::MaterialDeletionRequested(event),
        result_bytes: None,
    }))
    .await?;
    stored_result(receipt).map(|result| (result, false))
}

/// Judges the person, the material and the right to ask against one fresh
/// snapshot.
async fn authorize(
    reads: &dyn WorkbenchReadPort,
    access: std::sync::Arc<dyn AccessReadPort>,
    principal_id: Uuid,
    topic_id: Uuid,
    material_id: Uuid,
) -> Result<Authorized, WorkbenchError> {
    let authorization = AccessService::new(access.clone())
        .topic_access(principal_id, topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if !authorization.allowed {
        return Err(WorkbenchError::NotFound);
    }
    let snapshot = reads
        .workbench_snapshot(topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if !AccessService::<dyn AccessReadPort>::topic_decision(principal_id, &snapshot.access).allowed
    {
        return Err(WorkbenchError::NotFound);
    }
    let fold = Fold::from_snapshot(&snapshot);
    if !allowed_materials(principal_id, &snapshot, &fold).contains(&material_id) {
        return Err(WorkbenchError::NotFound);
    }
    let refs = fold
        .materials
        .get(&material_id)
        .filter(|refs| refs.registration.topic_id == topic_id && !refs.malformed())
        .ok_or(WorkbenchError::NotFound)?;
    let administrators = administrators_if_needed(&*access, principal_id, refs).await?;
    let none = SharingAdministrators::default();
    let judged = administrators.as_ref().unwrap_or(&none);
    if !refs.deletion_requestable_by(principal_id, judged) {
        return Err(WorkbenchError::NotFound);
    }
    Ok(Authorized {
        snapshot,
        fold,
        administrators,
    })
}

/// The registrant needs no policy; anyone else is judged by it.
async fn administrators_if_needed(
    access: &dyn AccessReadPort,
    principal_id: Uuid,
    refs: &MaterialRefs,
) -> Result<Option<SharingAdministrators>, WorkbenchError> {
    if principal_id == refs.registration.registered_by {
        Ok(None)
    } else {
        Ok(Some(access.sharing_administrators().await?))
    }
}

/// The receipt of the command that made the first request, found from the
/// event alone: its sender and command id are in the event header, and the
/// request it carried is fully determined by the material.
async fn first_receipt(
    commit: &dyn crate::CommitPort,
    topic_id: Uuid,
    material_id: Uuid,
    command_type: &'static str,
    first: &DeletionRefs,
) -> Result<crate::CommitReceipt, WorkbenchError> {
    let sender = first.actor.ok_or(WorkbenchError::Unavailable)?;
    let digest = request_digest(&WorkbenchCommandWire {
        command_id: first.command_id,
        topic_id,
        action: WorkbenchActionWire::RequestMaterialDeletion { material_id },
    })?;
    commit
        .lookup_idempotent(
            &IdempotencyKey {
                principal_id: sender,
                command_type: command_type.into(),
                scope_marker: topic_id.to_string(),
                key: first.command_id,
            },
            digest,
        )
        .await?
        .ok_or(WorkbenchError::Unavailable)
}

/// The result of a request a recovery replay wrote. The replay stored no
/// person's receipt; its own idempotency record (key `recovery-replay:<cause>`,
/// committed with the event) holds the event's cursor tokens, and the target
/// is the material. An absent record stays the retryable `Unavailable`.
async fn replayed_result(
    commit: &dyn crate::CommitPort,
    material_id: Uuid,
    first: &DeletionRefs,
) -> Result<WorkbenchResultWire, WorkbenchError> {
    let receipt = crate::recovery_replay::deletion_replay_receipt(commit, first.command_id)
        .await?
        .ok_or(WorkbenchError::Unavailable)?;
    let cursor = receipt
        .cursor_tokens
        .into_iter()
        .last()
        .filter(|cursor| !cursor.is_empty())
        .ok_or(WorkbenchError::Unavailable)?;
    Ok(WorkbenchResultWire {
        target_id: material_id,
        cursor,
    })
}

/// The result of a stored receipt. A receipt that carries no event (a bound
/// duplicate) keeps the cursor of the result it acknowledged.
fn stored_result(receipt: crate::CommitReceipt) -> Result<WorkbenchResultWire, WorkbenchError> {
    let mut result: WorkbenchResultWire =
        serde_json::from_slice(&receipt.result_bytes).map_err(|_| WorkbenchError::Unavailable)?;
    if let Some(cursor) = receipt.cursor_tokens.into_iter().last() {
        result.cursor = cursor;
    }
    if result.cursor.is_empty() {
        return Err(WorkbenchError::Unavailable);
    }
    Ok(result)
}

/// Stores `result` under `key` without an event or an effect, so a key that
/// acknowledged one material's request cannot later be taken for another's.
async fn bind_key(
    commit: &dyn crate::CommitPort,
    key: IdempotencyKey,
    digest: [u8; 32],
    result: &WorkbenchResultWire,
) -> Result<(), WorkbenchError> {
    let result_bytes = serde_json::to_vec(result).map_err(|_| WorkbenchError::Unavailable)?;
    commit
        .commit(crate::CommitBatch {
            expected_versions: Vec::new(),
            topic_guard: None,
            events: Vec::new(),
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: crate::IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes,
            },
        })
        .await?;
    Ok(())
}
