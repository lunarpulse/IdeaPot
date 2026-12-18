// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Removing again what a restore brought back (8.7).
//!
//! A restored database holds the bodies and file bytes a deletion request had
//! already removed: the removal (8.5, 8.6) is undone together with the
//! database and the bucket. [`crate::recovery_replay::replay`] writes the
//! request back into the ledger; [`erase_restored`] then carries the request
//! out again, through the same services as the first time
//! ([`erase_requested`], [`erase_blobs`]) and the same removal list
//! ([`RemovalTargets`]), so a restored copy is opened only when the stored
//! text and the file bytes are confirmed gone in the stores themselves.
//!
//! [`count_unerased`] is the read-only counterpart: the number of requests
//! whose removal cannot be confirmed by reading alone (`recovery-check`). Both
//! look only at requests the restored ledger holds ([`Reflected`]): a request
//! the ledger does not hold yet is counted by the replay's pending count, and a
//! material the restored database does not have has nothing to remove. A
//! request several effects name (a retried request keeps its cause) is handled
//! once. Nothing here is text: a failed store leaves the request unconfirmed
//! and says nothing else.

use std::collections::BTreeSet;

use crate::recovery::RecoveryEffect;
use crate::recovery_replay::{
    confirm_deletions, count_pending, replay, Reflected, ReplayError, ReplayPorts, ReplayReport,
};
use crate::services::blob_erasure::{confirm_removed, erase_blobs, upload_read_removed};
use crate::services::content_erasure::{erase_requested, read_back};
use crate::services::deletion_targets::{RemovalTargets, TraceStatus};
use crate::{AiSessionReadPort, BlobEraserPort, ContentEraserPort, Uuid, WorkbenchReadPort};

/// The ports of one removal pass over a restored database. `replay.commit`
/// is never written here; it only completes the ports the ledger is read with.
#[derive(Clone, Copy)]
pub struct RestoredErasurePorts<'a> {
    pub replay: ReplayPorts<'a>,
    pub workbench: &'a dyn WorkbenchReadPort,
    pub sessions: &'a dyn AiSessionReadPort,
    pub text: &'a dyn ContentEraserPort,
    /// The blob store of the restored installation, when one is configured.
    /// Without it no file original can be confirmed removed.
    pub blobs: Option<&'a dyn BlobEraserPort>,
}

/// What one pass found for one restored deletion request. Ids and flags only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestoredErasure {
    pub cause_event_id: Uuid,
    pub request_event_id: Uuid,
    pub material_id: Uuid,
    /// Every stored text of the request is confirmed removed.
    pub texts_removed: bool,
    /// Every file original of the request is confirmed removed (`true` when
    /// the material has none).
    pub blobs_removed: bool,
    pub trace: TraceStatus,
}

impl RestoredErasure {
    /// Whether the restored copy no longer holds the text or the bytes the
    /// request asked to delete.
    pub const fn confirmed(&self) -> bool {
        self.texts_removed && self.blobs_removed
    }
}

struct DeletionRequest {
    cause_event_id: Uuid,
    request_event_id: Uuid,
    material_id: Uuid,
    topic_id: Uuid,
}

/// The requests of `effects` the restored ledger holds, once each. A request
/// not in the ledger is an error when `require`, and otherwise left to the
/// replay's pending count. A request the record refused (`Unaccepted`) never
/// happened and has nothing to remove; an unproven one is an error when
/// `require` (the replay already refused it) and otherwise left to the
/// pending count: nothing is removed for a request nobody proved.
async fn requests(
    ports: &RestoredErasurePorts<'_>,
    effects: &[RecoveryEffect],
    require: bool,
) -> Result<Vec<DeletionRequest>, ReplayError> {
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for confirmation in confirm_deletions(ports.replay, effects).await? {
        match confirmation.reflected {
            Reflected::TargetAbsent | Reflected::Unaccepted => continue,
            Reflected::Missing if require => {
                return Err(ReplayError::Inconsistent(
                    "a deletion request of the record is not in the restored ledger".into(),
                ));
            }
            Reflected::Unproven if require => return Err(ReplayError::Unproven(1)),
            Reflected::Missing | Reflected::Unproven => continue,
            Reflected::Original | Reflected::Replayed | Reflected::ByOtherRequest => {}
        }
        let request_event_id = confirmation.request_event_id.ok_or_else(|| {
            ReplayError::Inconsistent("a reflected deletion request names no event".into())
        })?;
        if seen.insert(request_event_id) {
            found.push(DeletionRequest {
                cause_event_id: confirmation.cause_event_id,
                request_event_id,
                material_id: confirmation.material_id,
                topic_id: confirmation.topic_id,
            });
        }
    }
    Ok(found)
}

async fn trace(
    ports: &RestoredErasurePorts<'_>,
    request: &DeletionRequest,
) -> Result<RemovalTargets, ReplayError> {
    let snapshot = ports
        .workbench
        .workbench_snapshot(request.topic_id)
        .await?
        .ok_or_else(|| {
            ReplayError::Inconsistent(
                "the topic of a deletion request is not in the restored database".into(),
            )
        })?;
    RemovalTargets::trace(&snapshot, ports.sessions, request.request_event_id)
        .await?
        .ok_or_else(|| {
            ReplayError::Inconsistent(
                "a deletion request of the restored ledger lists no removal target".into(),
            )
        })
}

/// Adds the uploads reserved for the material and never committed: part of
/// what the restored copy may hold, so a failed read fails the pass. Read
/// after [`erase_requested`] in the erasing pass, so a failure leaves the
/// texts already erased, as the ordinary pass does.
async fn with_uploads(
    ports: &RestoredErasurePorts<'_>,
    targets: RemovalTargets,
) -> Result<RemovalTargets, ReplayError> {
    Ok(targets
        .with_reserved_uploads(
            ports.text,
            ports.replay.commit,
            ports.replay.clock.now_micros(),
        )
        .await?)
}

/// Carries out every deletion request of `effects` that the restored ledger
/// holds, and confirms each in the stores themselves. Run it after
/// [`crate::recovery_replay::replay`]: an effect whose request the ledger
/// still lacks is an `Inconsistent` error. A store that fails leaves its
/// request unconfirmed in the result (see [`RestoredErasure::confirmed`]); a
/// failed pass is repeated until it is confirmed and reaches the same state.
pub async fn erase_restored(
    ports: RestoredErasurePorts<'_>,
    effects: &[RecoveryEffect],
) -> Result<Vec<RestoredErasure>, ReplayError> {
    let mut erased = Vec::new();
    for request in requests(&ports, effects, true).await? {
        let traced = trace(&ports, &request).await?;
        // The texts do not depend on the reservations: they go first.
        let text = erase_requested(ports.text, &traced).await;
        let targets = with_uploads(&ports, traced).await?;
        let blobs_removed = if !targets.holds_blobs() {
            true
        } else if let Some(blobs) = ports.blobs {
            erase_blobs(blobs, &targets).await.blobs_removed()
        } else {
            false
        };
        erased.push(RestoredErasure {
            cause_event_id: request.cause_event_id,
            request_event_id: request.request_event_id,
            material_id: request.material_id,
            texts_removed: text.texts_removed(),
            blobs_removed,
            trace: text.trace,
        });
    }
    Ok(erased)
}

/// Whether reading alone shows every target removed: no stored body for any
/// listed reference and an erasure record for each, and every listed key
/// missing from a blob store whose retention settings are confirmed.
pub(crate) async fn removed_by_reading(
    ports: &RestoredErasurePorts<'_>,
    targets: &RemovalTargets,
) -> bool {
    texts_read_removed(ports, targets).await && blobs_read_removed(ports, targets).await
}

/// Whether reading alone shows every stored text of `targets` removed: no
/// stored body for any listed reference and an erasure record for each.
pub(crate) async fn texts_read_removed(
    ports: &RestoredErasurePorts<'_>,
    targets: &RemovalTargets,
) -> bool {
    for target in targets.targets() {
        if target.content.is_empty() {
            continue;
        }
        if read_back(ports.text, &target.content).await.is_err() {
            return false;
        }
    }
    true
}

/// Whether reading alone shows every listed key missing and without any
/// version or delete marker under it, in a blob store whose retention settings
/// are confirmed too (`true` when no file is listed). A key whose history
/// cannot be read is not confirmed. The same holds for every upload reserved
/// for the material and never committed, and only once its reservation has
/// expired: before that a late write may still land, so reading cannot confirm.
pub(crate) async fn blobs_read_removed(
    ports: &RestoredErasurePorts<'_>,
    targets: &RemovalTargets,
) -> bool {
    let mut holds_blob = false;
    for target in targets.targets() {
        if let Some(blob) = &target.blob {
            let Some(store) = ports.blobs else {
                return false;
            };
            if confirm_removed(store, blob).await.is_err() {
                return false;
            }
            holds_blob = true;
        }
    }
    for upload in targets.uploads() {
        let Some(store) = ports.blobs else {
            return false;
        };
        if !upload_read_removed(store, upload).await {
            return false;
        }
        holds_blob = true;
    }
    match (holds_blob, ports.blobs) {
        (true, Some(store)) => store.confirm_unretained().await.is_ok(),
        _ => true,
    }
}

/// What a successful [`restore_apply`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestoreApplied {
    pub report: ReplayReport,
    /// Deletion requests carried out and confirmed removed.
    pub erased: usize,
}

/// Everything a restored database still lacks: the effects a replay would
/// apply plus the restored deletion requests whose removal reading does not
/// confirm. Read only.
pub async fn pending_total(
    ports: ReplayPorts<'_>,
    erasure: RestoredErasurePorts<'_>,
    effects: &[RecoveryEffect],
) -> Result<usize, ReplayError> {
    Ok(count_pending(ports, effects).await? + count_unerased(erasure, effects).await?)
}

/// Replays `effects`, carries out their deletion requests, and succeeds only
/// when every request is confirmed removed in the stores and nothing is left
/// pending: the restored copy may be opened only then. Repeatable; a failed
/// run is repeated until it reaches the same end state.
pub async fn restore_apply(
    ports: ReplayPorts<'_>,
    erasure: RestoredErasurePorts<'_>,
    effects: &[RecoveryEffect],
) -> Result<RestoreApplied, ReplayError> {
    let report = replay(ports, effects).await?;
    let erased = erase_restored(erasure, effects).await?;
    let unconfirmed = erased.iter().filter(|erased| !erased.confirmed()).count();
    if unconfirmed > 0 {
        return Err(ReplayError::Inconsistent(format!(
            "{unconfirmed} deletion request(s) are not confirmed removed in the restored stores"
        )));
    }
    let pending = pending_total(ports, erasure, effects).await?;
    if pending > 0 {
        return Err(ReplayError::Inconsistent(format!(
            "{pending} effect(s) are still pending after the replay"
        )));
    }
    Ok(RestoreApplied {
        report,
        erased: erased.len(),
    })
}

/// Restored requests whose removal reading alone does not confirm (read
/// only: nothing is erased). A request not yet in the ledger is not counted
/// here but by [`crate::recovery_replay::count_pending`].
pub async fn count_unerased(
    ports: RestoredErasurePorts<'_>,
    effects: &[RecoveryEffect],
) -> Result<usize, ReplayError> {
    let mut unerased = 0;
    for request in requests(&ports, effects, false).await? {
        let targets = with_uploads(&ports, trace(&ports, &request).await?).await?;
        if !removed_by_reading(&ports, &targets).await {
            unerased += 1;
        }
    }
    Ok(unerased)
}
