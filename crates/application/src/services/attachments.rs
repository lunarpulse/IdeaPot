// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! AD-12 attachment lifecycle: the one path that stores attachment bytes
//! (reserve, then put) and the daemon cleanup pass (claim, delete, finish).
//!
//! A reservation binds a blob key to the uploading principal and topic until
//! it expires. A registration commit turns it `Committed` in the same
//! transaction; cleanup only ever deletes blobs whose reservation it moved to
//! `Reclaiming` first, so committed or unexpired originals are never removed.

use crate::{
    attachment_lifecycle::AttachmentLifecycle, AttachmentReservation, BlobKey, BlobRef,
    BlobStoreError, BlobStorePort, ClockPort, ContentStorePort, IdPort, PortError,
    ReservationState, Uuid,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentStoreError {
    /// The reservation could not be recorded; nothing was stored.
    Reservation(PortError),
    /// The bytes could not be stored; the reservation expires unused.
    Blob(BlobStoreError),
}

impl core::fmt::Display for AttachmentStoreError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Reservation(error) => write!(f, "attachment reservation failed: {error}"),
            Self::Blob(error) => write!(f, "attachment upload failed: {error}"),
        }
    }
}

impl std::error::Error for AttachmentStoreError {}

/// The ports and lifecycle settings one attachment upload stores through.
#[derive(Clone, Copy)]
pub struct StoreAttachmentPorts<'a> {
    pub content: &'a dyn ContentStorePort,
    pub blobs: &'a dyn BlobStorePort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
    pub lifecycle: &'a AttachmentLifecycle,
}

/// One upload: who stores which bytes for which topic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreAttachmentRequest {
    pub principal_id: Uuid,
    pub topic_id: Uuid,
    pub bytes: Vec<u8>,
    /// The material this upload is a revision of, when the caller names one.
    /// Recorded on the reservation so a deletion request for that material
    /// refuses the later revision commit and names the key for removal;
    /// `None` keeps a registration or untargeted upload as it was.
    pub target_material_id: Option<Uuid>,
}

/// Stores upload bytes for `principal_id` in `topic_id`: records an expiring
/// reservation under a fresh key, then puts the bytes under that key. The
/// server upload route and every other attachment writer use this path.
pub async fn store_attachment(
    ports: &StoreAttachmentPorts<'_>,
    request: StoreAttachmentRequest,
) -> Result<BlobRef, AttachmentStoreError> {
    let StoreAttachmentPorts {
        content,
        blobs,
        ids,
        clock,
        lifecycle,
    } = *ports;
    let StoreAttachmentRequest {
        principal_id,
        topic_id,
        bytes,
        target_material_id,
    } = request;
    let reserved_at_micros = clock.now_micros();
    let expires_at_micros = lifecycle
        .reservation_ttl_micros()
        .and_then(|ttl| reserved_at_micros.checked_add(ttl))
        .ok_or_else(|| {
            AttachmentStoreError::Reservation(PortError::Unavailable(
                "reservation expiry overflows".into(),
            ))
        })?;
    let key = BlobKey(ids.next_uuid());
    content
        .reserve_attachment(&AttachmentReservation {
            key,
            principal_id,
            topic_id,
            state: ReservationState::Reserved,
            reserved_at_micros,
            expires_at_micros,
            target_material_id,
        })
        .await
        .map_err(AttachmentStoreError::Reservation)?;
    blobs
        .put(key, bytes)
        .await
        .map_err(AttachmentStoreError::Blob)
}

/// Outcome of one cleanup pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReclaimReport {
    /// Reservations whose blob is gone and that are now `Reclaimed`.
    pub reclaimed: Vec<BlobKey>,
    /// Reservations left `Reclaiming`; the next pass retries them.
    pub failed: Vec<(BlobKey, String)>,
}

/// One cleanup pass: claims expired reservations (and any left `Reclaiming`
/// by an interrupted pass), deletes each blob, then marks it `Reclaimed`.
/// A failed delete or finish leaves the row `Reclaiming` and is reported;
/// a failed claim aborts the pass before any delete.
pub async fn reclaim_expired(
    content: &dyn ContentStorePort,
    blobs: &dyn BlobStorePort,
    clock: &dyn ClockPort,
    lifecycle: &AttachmentLifecycle,
) -> Result<ReclaimReport, PortError> {
    let claimed = content
        .claim_expired_reservations(clock.now_micros(), lifecycle.cleanup_batch_size)
        .await?;
    let mut report = ReclaimReport::default();
    for reservation in claimed {
        if let Err(error) = blobs.delete(&reservation.key).await {
            report.failed.push((reservation.key, error.to_string()));
            continue;
        }
        match content.finish_reclaim(&reservation.key).await {
            Ok(()) => report.reclaimed.push(reservation.key),
            Err(error) => report.failed.push((reservation.key, error.to_string())),
        }
    }
    Ok(report)
}
