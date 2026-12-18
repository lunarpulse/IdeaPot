// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Carries out the removal a deletion request made listable, and confirms it
//! in the store itself (AD-4, AD-12).
//!
//! [`erase_requested`] takes the targets [`RemovalTargets`] derived from the
//! request and, target by target, removes their stored bodies through
//! [`ContentEraserPort`]. A target counts as [`TargetState::Removed`] only
//! when the store was then read again and answered that the body is gone and
//! that an erasure record names the reference: the report never says removed
//! because a call returned. Any failure leaves the target
//! [`TargetState::Unconfirmed`] with a closed reason; nothing in the report
//! is text, so a failed pass cannot leak what it was removing.
//!
//! The pass is idempotent and holds no state of its own: it is derived from
//! the ledger and the store on each run, so running it again after a failure,
//! a crash or a completed run reaches the same report. Only the stored text is
//! this pass's business. A file's bytes belong to `BlobStorePort` and are
//! reported as still held ([`TargetErasure::blob`]) until
//! [`super::blob_erasure::erase_blobs`] removes them; the ledger keeps only
//! ids, hashes and references and is never rewritten.
//!
//! A stored text is not only a content row. The receipt of a private question
//! or a share summary that an earlier release stored holds the answer inline,
//! so the store is also asked ([`ContentEraserPort::answer_receipt_bodies`])
//! whether a receipt still holds the body of a listed reference; one that does
//! is `StillStored`, and one the store cannot attribute or read is
//! `Unreadable`. [`ContentEraserPort::erase`] rewrites such receipts into
//! their reference-only form in the transaction that removes the body.

use ideapot_kernel::blob::BlobRef;

use super::deletion_targets::{RemovalKind, RemovalTargets, TraceStatus};
use crate::{ContentEraserPort, ContentRef, Uuid};

/// Why a target is not confirmed removed. Closed: no store message is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unconfirmed {
    /// The store failed the removal.
    EraseFailed,
    /// The store still returns a body for a listed reference.
    StillStored,
    /// The store could not be read to check the removal.
    Unreadable,
    /// The body is gone but no erasure record names the reference.
    NoErasureRecord,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetState {
    /// Every listed body is absent from the store and recorded as erased.
    Removed,
    Unconfirmed(Unconfirmed),
}

/// What one pass found for one removal target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetErasure {
    pub kind: RemovalKind,
    pub material_id: Uuid,
    pub material_version: u64,
    pub state: TargetState,
    /// The file bytes of the copy. This pass does not touch them: while it is
    /// set the bytes are still held by the blob store.
    pub blob: Option<BlobRef>,
}

/// The result of one pass for one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErasureReport {
    pub cause_event_id: Uuid,
    pub material_id: Uuid,
    pub targets: Vec<TargetErasure>,
    /// Whether every AI output could be tied to the request or to nothing.
    pub trace: TraceStatus,
}

impl ErasureReport {
    /// Whether the stored text of every listed target is confirmed removed.
    /// It says nothing about file bytes and nothing about outputs whose
    /// dependencies were never recorded (`trace`).
    pub fn texts_removed(&self) -> bool {
        self.targets
            .iter()
            .all(|target| target.state == TargetState::Removed)
    }

    /// The targets a retry still has to bring to `Removed`.
    pub fn unconfirmed(&self) -> impl Iterator<Item = &TargetErasure> {
        self.targets
            .iter()
            .filter(|target| target.state != TargetState::Removed)
    }

    /// The file bytes this pass leaves to the blob store.
    pub fn blobs_held(&self) -> impl Iterator<Item = &BlobRef> {
        self.targets
            .iter()
            .filter_map(|target| target.blob.as_ref())
    }
}

/// Removes the stored text of every target and reads the store again to
/// confirm each one. Never fails as a whole: a target the store would not
/// give up is reported `Unconfirmed` and the rest are still attempted.
pub async fn erase_requested(
    store: &dyn ContentEraserPort,
    targets: &RemovalTargets,
) -> ErasureReport {
    let cause = targets.cause_event_id();
    let mut report = Vec::with_capacity(targets.targets().len());
    for target in targets.targets() {
        report.push(TargetErasure {
            kind: target.kind,
            material_id: target.material_id,
            material_version: target.material_version,
            state: erase_one(store, cause, &target.content).await,
            blob: target.blob,
        });
    }
    ErasureReport {
        cause_event_id: cause,
        material_id: targets.material_id(),
        targets: report,
        trace: targets.trace_status(),
    }
}

async fn erase_one(
    store: &dyn ContentEraserPort,
    cause: Uuid,
    references: &[ContentRef],
) -> TargetState {
    if references.is_empty() {
        return TargetState::Removed;
    }
    if store.erase(cause, references).await.is_err() {
        return TargetState::Unconfirmed(Unconfirmed::EraseFailed);
    }
    match read_back(store, references).await {
        Ok(()) => TargetState::Removed,
        Err(reason) => TargetState::Unconfirmed(reason),
    }
}

/// Reads the store again for a non-empty reference list: no stored body for
/// any reference, an erasure record for each, and no stored receipt that
/// still holds one of them as an inline answer. Shared with the recovery
/// path, which confirms by reading alone.
pub(crate) async fn read_back(
    store: &dyn ContentEraserPort,
    references: &[ContentRef],
) -> Result<(), Unconfirmed> {
    for reference in references {
        match store.get(reference).await {
            Ok(None) => {}
            Ok(Some(_)) => return Err(Unconfirmed::StillStored),
            Err(_) => return Err(Unconfirmed::Unreadable),
        }
    }
    match store.erased(references).await {
        Ok(records)
            if references
                .iter()
                .all(|reference| records.iter().any(|record| &record.reference == reference)) => {}
        Ok(_) => return Err(Unconfirmed::NoErasureRecord),
        Err(_) => return Err(Unconfirmed::Unreadable),
    }
    match store.answer_receipt_bodies(references).await {
        Ok(held) if held.is_empty() => Ok(()),
        Ok(_) => Err(Unconfirmed::StillStored),
        Err(_) => Err(Unconfirmed::Unreadable),
    }
}
