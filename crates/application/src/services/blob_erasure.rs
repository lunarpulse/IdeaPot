// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Removes the bytes of every file original a deletion request listed, and
//! confirms it in the blob store itself (AD-1, AD-12).
//!
//! [`erase_blobs`] takes the [`RemovalTargets`] derived from the request and
//! deletes the key of every target that carries a [`BlobRef`]: each revision
//! of a file was uploaded under its own key, so each is its own target. A
//! target counts as [`BlobState::Removed`] only when, in the same pass, its
//! `delete` succeeded, a following `get` answered `Missing`,
//! [`BlobEraserPort::confirm_key_unretained`] proved the key's own version
//! history empty, and [`BlobEraserPort::confirm_unretained`] then succeeded.
//! The last two checks are what make `Missing` mean that no object version
//! holds the bytes: in a bucket that keeps versions or locks objects, a deleted
//! key can still have its bytes, and the key's history shows it even when the
//! bucket's settings changed after the last look. The report never says
//! removed because a call returned.
//!
//! Any failure leaves the target [`BlobState::Unconfirmed`] with a closed
//! reason; nothing in the report is text, so a failed pass cannot leak what it
//! was removing. A failed key does not stop the others. The pass holds no
//! state: it is derived from the removal list and the store on each run, so
//! running it again after a failure or a completed run reaches the same
//! report (deleting a deleted key succeeds).
//!
//! The `material_attachment` rows (key, digest, size) are not touched: they
//! are how a retry finds the keys. Only the stored bytes are this pass's
//! business.

use ideapot_kernel::blob::BlobRef;

use super::deletion_targets::RemovalTargets;
use crate::{BlobEraserPort, BlobStoreError, Uuid};

/// Why a blob is not confirmed removed. Closed: no store message is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlobUnconfirmed {
    /// The store failed the deletion of the key.
    DeleteFailed,
    /// The store still returns bytes under the key (a delete that did
    /// nothing, or bytes that no longer match the reference), or the key's
    /// version history still holds a version or delete marker.
    StillStored,
    /// The store could not be read to check the deletion.
    Unreadable,
    /// The key is gone but the key's version history or the store's retention
    /// settings could not be shown to keep no object versions, locks or
    /// default retention.
    RetentionUnverified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlobState {
    /// The key was deleted, reads as absent, and the store keeps no versions.
    Removed,
    Unconfirmed(BlobUnconfirmed),
}

/// What one pass found for one stored file original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobErasure {
    pub material_id: Uuid,
    pub material_version: u64,
    pub blob: BlobRef,
    pub state: BlobState,
}

/// The result of one pass for one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobErasureReport {
    pub cause_event_id: Uuid,
    pub material_id: Uuid,
    pub blobs: Vec<BlobErasure>,
}

impl BlobErasureReport {
    /// Whether every listed file original is confirmed removed. A request
    /// with no file originals has nothing left to remove.
    pub fn blobs_removed(&self) -> bool {
        self.blobs
            .iter()
            .all(|blob| blob.state == BlobState::Removed)
    }

    /// The blobs a retry still has to bring to `Removed`.
    pub fn unconfirmed(&self) -> impl Iterator<Item = &BlobErasure> {
        self.blobs
            .iter()
            .filter(|blob| blob.state != BlobState::Removed)
    }
}

/// Deletes the key of every file original in `targets` and reads the store
/// again to confirm each one. Never fails as a whole: a key the store would
/// not give up is reported `Unconfirmed` and the rest are still attempted.
pub async fn erase_blobs(
    blobs: &dyn BlobEraserPort,
    targets: &RemovalTargets,
) -> BlobErasureReport {
    let mut report = Vec::new();
    // Targets whose key was deleted and now reads as absent: they are only
    // complete once the retention settings are confirmed for this pass.
    let mut absent = Vec::new();
    for target in targets.targets() {
        let Some(blob) = target.blob else {
            continue;
        };
        let state = match delete_and_read_again(blobs, &blob).await {
            Ok(()) => {
                absent.push(report.len());
                BlobState::Removed
            }
            Err(reason) => BlobState::Unconfirmed(reason),
        };
        report.push(BlobErasure {
            material_id: target.material_id,
            material_version: target.material_version,
            blob,
            state,
        });
    }
    if !absent.is_empty() && blobs.confirm_unretained().await.is_err() {
        for index in absent {
            report[index].state = BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified);
        }
    }
    BlobErasureReport {
        cause_event_id: targets.cause_event_id(),
        material_id: targets.material_id(),
        blobs: report,
    }
}

async fn delete_and_read_again(
    blobs: &dyn BlobEraserPort,
    blob: &BlobRef,
) -> Result<(), BlobUnconfirmed> {
    if blobs.delete(&blob.key).await.is_err() {
        return Err(BlobUnconfirmed::DeleteFailed);
    }
    confirm_removed(blobs, blob).await
}

/// Confirms a key by reading alone: it reads as `Missing`, and then its
/// version history shows nothing held under it (`Integrity` is `StillStored`,
/// a history that could not be read is `RetentionUnverified`). Shared with the
/// recovery path, which confirms without deleting.
pub(crate) async fn confirm_removed(
    blobs: &dyn BlobEraserPort,
    blob: &BlobRef,
) -> Result<(), BlobUnconfirmed> {
    read_missing(blobs, blob).await?;
    match blobs.confirm_key_unretained(&blob.key).await {
        Ok(()) => Ok(()),
        Err(BlobStoreError::Integrity(_)) => Err(BlobUnconfirmed::StillStored),
        Err(BlobStoreError::Missing(_) | BlobStoreError::Storage(_)) => {
            Err(BlobUnconfirmed::RetentionUnverified)
        }
    }
}

/// Reads the key again: `Ok` only when the store answers `Missing`.
async fn read_missing(blobs: &dyn BlobEraserPort, blob: &BlobRef) -> Result<(), BlobUnconfirmed> {
    match blobs.get(blob).await {
        Err(BlobStoreError::Missing(_)) => Ok(()),
        Ok(_) | Err(BlobStoreError::Integrity(_)) => Err(BlobUnconfirmed::StillStored),
        Err(BlobStoreError::Storage(_)) => Err(BlobUnconfirmed::Unreadable),
    }
}
