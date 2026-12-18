// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What the requester of a deletion sees, and the one thing they can do (8.9).
//!
//! [`read_progress`] derives the stage of a requested deletion from
//! [`assess`] on every call; nothing is stored, so a reload reads the same
//! stores and gets the same answer. [`retry_removal`] runs the removal
//! ([`erase_requested`], [`erase_blobs`]) again and reads the same judgment
//! back. Both are for the people who may ask about the deletion and nobody
//! else: the gate is [`TopicWorkbenchService::material_read`] answering
//! `Pending`, so a reader, a non-member, a removed member, a hidden material, a
//! material with no request and another topic's material all get `NotFound`
//! and nothing is read or written for them; the gate is checked again after the
//! judgment, so a reader whose entitlement was revoked meanwhile gets `NotFound`
//! instead of the judgment.
//!
//! The answer is ids, closed codes and flags. A copy's label, a count, a time,
//! a title, a digest, an export or delivery number and a storage message are
//! never in it.

use ideapot_wire::workbench::{
    DeletionProgressWire, DeletionReasonWire, DeletionStageWire, MaterialReadWire,
};

use crate::ports::retention::RetentionTrackerPort;
use crate::recovery_erasure::RestoredErasurePorts;
use crate::recovery_replay::gate;
use crate::services::blob_erasure::erase_blobs;
use crate::services::content_erasure::erase_requested;
use crate::services::deletion_completion::{assess, AssessError, Blocker, DeletionStatus};
use crate::services::deletion_targets::RemovalTargets;
use crate::services::workbench::{TopicWorkbenchService, WorkbenchError};
use crate::{DomainEvent, RecoveryRecordPort, Uuid, WorkbenchSnapshot};

/// The ports one progress read or removal pass uses. `record` is the
/// configured recovery record; without one no request can be durable.
#[derive(Clone, Copy)]
pub struct DeletionProgressPorts<'a> {
    pub erasure: RestoredErasurePorts<'a>,
    pub tracker: &'a dyn RetentionTrackerPort,
    pub record: Option<&'a dyn RecoveryRecordPort>,
}

/// The longest the removal after an accepted request may run. The server
/// bounds its removal pass by it; the operator CLI bounds its removal pass
/// together with the judgment read that follows.
pub const REMOVAL_PASS_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);

/// A deletion request the person may ask about, found in one snapshot.
struct Request {
    snapshot: WorkbenchSnapshot,
    request_event_id: Uuid,
    remote_original: bool,
}

/// The reasons in the one fixed order the answer lists them.
const REASON_ORDER: [DeletionReasonWire; 6] = [
    DeletionReasonWire::TextsNotRemoved,
    DeletionReasonWire::BlobsNotRemoved,
    DeletionReasonWire::TraceIncomplete,
    DeletionReasonWire::RecordNotDurable,
    DeletionReasonWire::CopyRetained,
    DeletionReasonWire::InventoryUnattested,
];

const fn reason_of(blocker: &Blocker) -> DeletionReasonWire {
    match blocker {
        Blocker::TextsNotRemoved => DeletionReasonWire::TextsNotRemoved,
        Blocker::BlobsNotRemoved => DeletionReasonWire::BlobsNotRemoved,
        Blocker::TraceIncomplete { .. } => DeletionReasonWire::TraceIncomplete,
        Blocker::RecordNotDurable => DeletionReasonWire::RecordNotDurable,
        Blocker::CopyRetained { .. } => DeletionReasonWire::CopyRetained,
        Blocker::InventoryUnattested { .. } => DeletionReasonWire::InventoryUnattested,
    }
}

/// The closed, repeat-free, fixed-order reasons of the blockers.
fn reasons_of(blockers: &[Blocker]) -> Vec<DeletionReasonWire> {
    let present: Vec<DeletionReasonWire> = blockers.iter().map(reason_of).collect();
    REASON_ORDER
        .into_iter()
        .filter(|reason| present.contains(reason))
        .collect()
}

/// The stage of a status: `Confirmed` when nothing blocks, `Removing` while
/// the removal itself is not confirmed by reading, `Remaining` when it is and
/// something else is open.
fn stage_of(reasons: &[DeletionReasonWire]) -> DeletionStageWire {
    if reasons.is_empty() {
        DeletionStageWire::Confirmed
    } else if reasons.iter().any(|reason| {
        matches!(
            reason,
            DeletionReasonWire::TextsNotRemoved | DeletionReasonWire::BlobsNotRemoved
        )
    }) {
        DeletionStageWire::Removing
    } else {
        DeletionStageWire::Remaining
    }
}

fn progress_of(
    material_id: Uuid,
    status: &DeletionStatus,
    remote_original: bool,
) -> DeletionProgressWire {
    let reasons = reasons_of(&status.blockers);
    DeletionProgressWire {
        material_id,
        stage: stage_of(&reasons),
        reasons,
        outside_copy: !status.outside_copies.is_empty(),
        remote_original,
    }
}

/// Whether `principal` may ask about the deletion of `material_id`
/// (`material_read` answers `Pending`). Every other case is `NotFound`.
async fn gate_passes(
    workbench: &TopicWorkbenchService,
    principal: Uuid,
    topic_id: Uuid,
    material_id: Uuid,
) -> Result<(), WorkbenchError> {
    match workbench
        .material_read(principal, topic_id, material_id, None)
        .await?
    {
        MaterialReadWire::Pending {
            material_id: pending,
        } if pending == material_id => Ok(()),
        _ => Err(WorkbenchError::NotFound),
    }
}

/// The deletion request of `material_id`, only when `principal` may ask about
/// it (see [`gate_passes`]). Every other case is `NotFound`.
async fn request_of(
    workbench: &TopicWorkbenchService,
    ports: &DeletionProgressPorts<'_>,
    principal: Uuid,
    topic_id: Uuid,
    material_id: Uuid,
) -> Result<Request, WorkbenchError> {
    gate_passes(workbench, principal, topic_id, material_id).await?;
    let snapshot = ports
        .erasure
        .workbench
        .workbench_snapshot(topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    let request_event_id = snapshot
        .events
        .iter()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::MaterialDeletionRequested(event) if event.material_id == material_id => {
                Some(recorded.header.event_id)
            }
            _ => None,
        })
        .ok_or(WorkbenchError::NotFound)?;
    let remote_original = snapshot.events.iter().any(|recorded| {
        matches!(
            &recorded.event,
            DomainEvent::MaterialRegistered(registered)
                if registered.material_id == material_id && registered.connector.is_some()
        )
    });
    Ok(Request {
        snapshot,
        request_event_id,
        remote_original,
    })
}

/// The judgment of `request`, read now. A recovery record that is not
/// configured or does not verify is `RecordNotDurable`; the reason of the
/// failure is not kept.
async fn judge(
    ports: &DeletionProgressPorts<'_>,
    topic_id: Uuid,
    material_id: Uuid,
    request: &Request,
) -> Result<DeletionProgressWire, WorkbenchError> {
    let verified = match ports.record {
        Some(record) => gate(record, None).await.ok(),
        None => None,
    };
    let status = assess(
        ports.erasure,
        ports.tracker,
        verified.as_ref(),
        topic_id,
        request.request_event_id,
    )
    .await
    .map_err(|error| match error {
        AssessError::NoSuchRequest => WorkbenchError::NotFound,
        AssessError::Unavailable => WorkbenchError::Unavailable,
    })?;
    Ok(progress_of(material_id, &status, request.remote_original))
}

/// The stage and closed reasons of the deletion `principal` requested or may
/// ask about. Read only.
pub async fn read_progress(
    workbench: &TopicWorkbenchService,
    ports: DeletionProgressPorts<'_>,
    principal: Uuid,
    topic_id: Uuid,
    material_id: Uuid,
) -> Result<DeletionProgressWire, WorkbenchError> {
    let request = request_of(workbench, &ports, principal, topic_id, material_id).await?;
    let judgment = judge(&ports, topic_id, material_id, &request).await;
    gate_passes(workbench, principal, topic_id, material_id).await?;
    judgment
}

/// Runs the removal of the request (stored texts, then file keys when a blob
/// store is configured) without judging it: the recovery record is not read.
/// Same gate as [`read_progress`]. The removal is idempotent, so a repeated or
/// concurrent call reaches the same state. A store that fails leaves its part
/// unconfirmed, which a later judgment says; it is not an error here.
async fn remove(
    ports: &DeletionProgressPorts<'_>,
    request: &Request,
) -> Result<(), WorkbenchError> {
    let traced = RemovalTargets::trace(
        &request.snapshot,
        ports.erasure.sessions,
        request.request_event_id,
    )
    .await?
    .ok_or(WorkbenchError::NotFound)?;
    // The stored texts do not depend on the reservations: they go first, so a
    // reservation read that fails leaves the texts removed.
    let _ = erase_requested(ports.erasure.text, &traced).await;
    let targets = traced
        .with_reserved_uploads(
            ports.erasure.text,
            ports.erasure.replay.commit,
            ports.erasure.replay.clock.now_micros(),
        )
        .await?;
    if let Some(blobs) = ports.erasure.blobs {
        if targets.holds_blobs() {
            let _ = erase_blobs(blobs, &targets).await;
        }
    }
    Ok(())
}

/// The removal alone, for the caller that does not need the judgment (the
/// automatic pass after a request). Only a person who may ask about the
/// deletion runs it; everyone else is `NotFound` and nothing is removed.
pub async fn remove_requested(
    workbench: &TopicWorkbenchService,
    ports: DeletionProgressPorts<'_>,
    principal: Uuid,
    topic_id: Uuid,
    material_id: Uuid,
) -> Result<(), WorkbenchError> {
    let request = request_of(workbench, &ports, principal, topic_id, material_id).await?;
    remove(&ports, &request).await
}

/// Runs the removal of the request again and returns the judgment read
/// afterwards (see [`remove_requested`]).
pub async fn retry_removal(
    workbench: &TopicWorkbenchService,
    ports: DeletionProgressPorts<'_>,
    principal: Uuid,
    topic_id: Uuid,
    material_id: Uuid,
) -> Result<DeletionProgressWire, WorkbenchError> {
    let request = request_of(workbench, &ports, principal, topic_id, material_id).await?;
    remove(&ports, &request).await?;
    let judgment = judge(&ports, topic_id, material_id, &request).await;
    gate_passes(workbench, principal, topic_id, material_id).await?;
    judgment
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy(kind: crate::CopyKind) -> Blocker {
        Blocker::InventoryUnattested { kind }
    }

    #[test]
    fn reasons_are_closed_repeat_free_and_in_a_fixed_order() {
        let reasons = reasons_of(&[
            copy(crate::CopyKind::Provider),
            Blocker::RecordNotDurable,
            copy(crate::CopyKind::Backup),
            Blocker::TextsNotRemoved,
        ]);
        assert_eq!(
            reasons,
            vec![
                DeletionReasonWire::TextsNotRemoved,
                DeletionReasonWire::RecordNotDurable,
                DeletionReasonWire::InventoryUnattested,
            ]
        );
    }

    #[test]
    fn the_stage_is_derived_from_the_reasons() {
        assert_eq!(stage_of(&[]), DeletionStageWire::Confirmed);
        assert_eq!(
            stage_of(&[DeletionReasonWire::TextsNotRemoved]),
            DeletionStageWire::Removing
        );
        assert_eq!(
            stage_of(&[
                DeletionReasonWire::BlobsNotRemoved,
                DeletionReasonWire::InventoryUnattested
            ]),
            DeletionStageWire::Removing
        );
        assert_eq!(
            stage_of(&[
                DeletionReasonWire::TraceIncomplete,
                DeletionReasonWire::RecordNotDurable,
                DeletionReasonWire::CopyRetained,
                DeletionReasonWire::InventoryUnattested
            ]),
            DeletionStageWire::Remaining
        );
    }
}
