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
//! The same sequence runs for every upload reserved for the material that no
//! ledger event committed ([`RemovalTargets::uploads`]): such a key is in no
//! ledger entry, so only the reservation names it. Its digest is unknown, so it
//! is read with the digest of no bytes: any answer but `Missing` is a stored
//! object. An upload may still be writing: expiry only ends the right to
//! commit it, not a put that began earlier. A key that reads absent is not
//! `Removed` until the upload's write has ended
//! ([`BlobUnconfirmed::RetentionUnverified`] until then): its reservation has
//! expired and is no longer `Reserved`, so no revision upload can start a put,
//! and the key's write guard can be taken, so none is outstanding. A put whose
//! writer never recorded its outcome (`ReservedUpload::outcome_unknown`: the
//! writer died with the put in flight) is [`BlobUnconfirmed::UploadOutcomeUnknown`]
//! on every pass, even when the key reads absent: the store may apply it later.
//!
//! The `material_attachment` rows (key, digest, size) are not touched: they
//! are how a retry finds the keys. Only the stored bytes are this pass's
//! business.

use ideapot_kernel::blob::{BlobKey, BlobRef};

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
    /// default retention, or the key belongs to an upload whose write has not
    /// ended (reservation unexpired or still `Reserved`, or its write guard
    /// held), so a write that began under it may still land.
    RetentionUnverified,
    /// The key belongs to an upload whose put began and whose writer never
    /// learned the outcome. The store may still publish that put, so no read
    /// of the key can confirm it removed; the deletion stays incomplete.
    UploadOutcomeUnknown,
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

/// What one pass found for one upload reserved for the material and never
/// committed: the key only, there is no revision to name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UploadErasure {
    pub key: BlobKey,
    pub state: BlobState,
}

/// The result of one pass for one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobErasureReport {
    pub cause_event_id: Uuid,
    pub material_id: Uuid,
    pub blobs: Vec<BlobErasure>,
    /// The uncommitted uploads reserved for the material.
    pub uploads: Vec<UploadErasure>,
}

impl BlobErasureReport {
    /// Whether every listed file original and every reserved upload is
    /// confirmed removed. A request with neither has nothing left to remove.
    pub fn blobs_removed(&self) -> bool {
        self.blobs
            .iter()
            .all(|blob| blob.state == BlobState::Removed)
            && self
                .uploads
                .iter()
                .all(|upload| upload.state == BlobState::Removed)
    }

    /// The file originals a retry still has to bring to `Removed`.
    pub fn unconfirmed(&self) -> impl Iterator<Item = &BlobErasure> {
        self.blobs
            .iter()
            .filter(|blob| blob.state != BlobState::Removed)
    }

    /// The reserved uploads a retry still has to bring to `Removed`.
    pub fn unconfirmed_uploads(&self) -> impl Iterator<Item = &UploadErasure> {
        self.uploads
            .iter()
            .filter(|upload| upload.state != BlobState::Removed)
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
    let mut uploads = Vec::new();
    // Targets whose key was deleted and now reads as absent: they are only
    // complete once the retention settings are confirmed for this pass.
    let mut absent = Vec::new();
    let mut absent_uploads = Vec::new();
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
    for upload in targets.uploads() {
        let probe = BlobRef::of(upload.key, &[]);
        let state = match delete_and_read_again(blobs, &probe).await {
            Ok(()) => {
                absent_uploads.push(uploads.len());
                // A write that has not ended (see `ReservedUpload::write_ended`)
                // may still land after this read: the absence is not final yet.
                // While the write is outstanding the writer may still settle
                // it, so the operator's action is to run the check again
                // (`RetentionUnverified`). Once the write has ended without a
                // recorded outcome the writer is gone: the put may land at any
                // time and the absence is never final.
                if !upload.write_ended {
                    BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
                } else if upload.outcome_unknown {
                    BlobState::Unconfirmed(BlobUnconfirmed::UploadOutcomeUnknown)
                } else {
                    BlobState::Removed
                }
            }
            Err(reason) => BlobState::Unconfirmed(reason),
        };
        uploads.push(UploadErasure {
            key: upload.key,
            state,
        });
    }
    if (!absent.is_empty() || !absent_uploads.is_empty())
        && blobs.confirm_unretained().await.is_err()
    {
        for index in absent {
            report[index].state = BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified);
        }
        for index in absent_uploads {
            uploads[index].state = BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified);
        }
    }
    BlobErasureReport {
        cause_event_id: targets.cause_event_id(),
        material_id: targets.material_id(),
        blobs: report,
        uploads,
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

/// Whether the upload `upload` read by `blobs` alone (no delete) is absent for
/// good: the key reads as `Missing`, its version history is empty, and its
/// write has ended (`write_ended`). The recovery path judges with this.
pub(crate) async fn upload_read_removed(
    blobs: &dyn BlobEraserPort,
    upload: &crate::services::deletion_targets::ReservedUpload,
) -> bool {
    upload.write_ended
        && !upload.outcome_unknown
        && confirm_removed(blobs, &BlobRef::of(upload.key, &[]))
            .await
            .is_ok()
}

/// Reads the key again: `Ok` only when the store answers `Missing`.
async fn read_missing(blobs: &dyn BlobEraserPort, blob: &BlobRef) -> Result<(), BlobUnconfirmed> {
    match blobs.get(blob).await {
        Err(BlobStoreError::Missing(_)) => Ok(()),
        Ok(_) | Err(BlobStoreError::Integrity(_)) => Err(BlobUnconfirmed::StillStored),
        Err(BlobStoreError::Storage(_)) => Err(BlobUnconfirmed::Unreadable),
    }
}
