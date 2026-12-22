// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! AD-12 attachment lifecycle: the one path that stores attachment bytes
//! (reserve, then put) and the daemon cleanup pass (claim, delete, prove the
//! key absent, finish).
//!
//! A reservation binds a blob key to the uploading principal and topic until
//! it expires. A registration commit turns it `Committed` in the same
//! transaction; cleanup only ever deletes blobs whose reservation it moved to
//! `Reclaiming` first, so committed or unexpired originals are never removed.

use super::material_deletion::deletion_guard_key;
use super::workbench::{allowed_materials, Fold};
use crate::{
    attachment_lifecycle::AttachmentLifecycle, AccessService, AttachmentReservation,
    BlobEraserPort, BlobKey, BlobRef, BlobStoreError, BlobStorePort, ClockPort, CommitPort,
    ContentStorePort, IdPort, IdempotencyKey, PortError, ReservationState, Uuid, WorkbenchReadPort,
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
    /// `None` keeps a registration or untargeted upload as it was. A caller
    /// that names a material goes through [`store_revision_attachment`],
    /// which judges and serializes the target before it is recorded.
    pub target_material_id: Option<Uuid>,
}

/// Stores upload bytes for `principal_id` in `topic_id`: records an expiring
/// reservation under a fresh key, then puts the bytes under that key. The
/// server upload route and every other attachment writer use this path.
pub async fn store_attachment(
    ports: &StoreAttachmentPorts<'_>,
    request: StoreAttachmentRequest,
) -> Result<BlobRef, AttachmentStoreError> {
    let StoreAttachmentRequest {
        principal_id,
        topic_id,
        bytes,
        target_material_id,
    } = request;
    let key = reserve_upload(ports, principal_id, topic_id, target_material_id).await?;
    put_upload(ports, key, bytes).await
}

/// The ports a revision upload judges its target with.
#[derive(Clone, Copy)]
pub struct RevisionUploadPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: &'a dyn WorkbenchReadPort,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevisionUploadError {
    /// The named material cannot be revised by this person through this
    /// topic. One answer for a material that does not exist, one hidden from
    /// them, one registered by someone else, one of another topic and one
    /// whose deletion was requested: nobody learns which, and nothing was
    /// reserved or stored.
    NotRevisable,
    /// The target could not be judged; nothing was reserved or stored.
    Unavailable(PortError),
    Store(AttachmentStoreError),
}

/// Stores the bytes of a revision of `material_id` for its registrant. The
/// target is judged and the key reserved while holding the material's
/// deletion guard, the one the deletion request holds across its decision and
/// commit: a reservation is therefore recorded either before the request
/// commits (and the commit moves it to reclaiming, where every later removal
/// pass lists it) or after it (and is refused here, because the request is
/// then in the ledger). The bytes are put after that guard is released, under
/// the key's own write guard ([`upload_write_guard_key`]) and only while the
/// reservation is still `Reserved`: a deletion request that committed in
/// between has moved it to `Reclaiming`, and the upload is then refused with
/// the same `NotRevisable`. The reservation is read again after the put, and
/// a writer that finds it no longer `Reserved` deletes its own bytes and is
/// refused, so a put that was outstanding while the request was decided never
/// leaves bytes behind. The removal pass treats the key's write as ended only
/// when it can take this guard.
pub async fn store_revision_attachment(
    ports: &StoreAttachmentPorts<'_>,
    revision: RevisionUploadPorts<'_>,
    principal_id: Uuid,
    topic_id: Uuid,
    material_id: Uuid,
    bytes: Vec<u8>,
) -> Result<BlobRef, RevisionUploadError> {
    let key = {
        let _guard = revision
            .commit
            .acquire_command_guard(&deletion_guard_key(topic_id, material_id))
            .await
            .map_err(RevisionUploadError::Unavailable)?;
        let snapshot = revision
            .reads
            .workbench_snapshot(topic_id)
            .await
            .map_err(RevisionUploadError::Unavailable)?
            .ok_or(RevisionUploadError::NotRevisable)?;
        if !AccessService::<dyn crate::AccessReadPort>::topic_decision(
            principal_id,
            &snapshot.access,
        )
        .allowed
        {
            return Err(RevisionUploadError::NotRevisable);
        }
        let fold = Fold::from_snapshot(&snapshot);
        let revisable = allowed_materials(principal_id, &snapshot, &fold).contains(&material_id)
            && fold.materials.get(&material_id).is_some_and(|refs| {
                refs.registration.topic_id == topic_id
                    && refs.registration.registered_by == principal_id
                    && !refs.text_blocked()
                    && !refs.malformed()
            });
        if !revisable {
            return Err(RevisionUploadError::NotRevisable);
        }
        reserve_upload(ports, principal_id, topic_id, Some(material_id))
            .await
            .map_err(RevisionUploadError::Store)?
    };
    publish_revision_upload(ports, revision, key, bytes).await
}

/// The guard that serializes the put of one upload key with the removal pass
/// that decides whether the key's write has ended. It is held by a process
/// or session, so it dies with a writer that crashes.
pub(crate) fn upload_write_guard_key(key: BlobKey) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: Uuid::nil(),
        command_type: "AttachmentUploadWrite".into(),
        scope_marker: "attachment-upload".into(),
        key: key.0,
    }
}

/// Whether the reservation of `key` is still `Reserved`: the only state in
/// which a revision upload may put its bytes and keep them.
async fn reservation_is_open(
    content: &dyn ContentStorePort,
    key: &BlobKey,
) -> Result<bool, RevisionUploadError> {
    let reservation = content
        .reservation(key)
        .await
        .map_err(RevisionUploadError::Unavailable)?;
    Ok(reservation.is_some_and(|reservation| reservation.state == ReservationState::Reserved))
}

/// Puts the bytes of a reserved revision upload under the key's write guard.
async fn publish_revision_upload(
    ports: &StoreAttachmentPorts<'_>,
    revision: RevisionUploadPorts<'_>,
    key: BlobKey,
    bytes: Vec<u8>,
) -> Result<BlobRef, RevisionUploadError> {
    let _write = revision
        .commit
        .acquire_command_guard(&upload_write_guard_key(key))
        .await
        .map_err(RevisionUploadError::Unavailable)?;
    if !reservation_is_open(ports.content, &key).await? {
        return Err(RevisionUploadError::NotRevisable);
    }
    // Recorded before the put is sent and removed only once the writer knows
    // its outcome: a writer that dies in between leaves the record, and the
    // removal of the material is then never confirmed (the store may still
    // apply the put after any check).
    ports
        .content
        .begin_upload_put(&key)
        .await
        .map_err(RevisionUploadError::Unavailable)?;
    let put = put_upload(ports, key, bytes).await;
    // An answer that proves the put did not publish anything under the key
    // settles it: a stored object (`Ok`) is found and deleted by the removal
    // pass, and different bytes already under the key (`Integrity`) mean this
    // put wrote nothing. A storage failure may be a timeout of a put the
    // store still applies, so it stays unsettled.
    if matches!(
        put,
        Ok(_) | Err(AttachmentStoreError::Blob(BlobStoreError::Integrity(_)))
    ) {
        ports
            .content
            .settle_upload_put(&key)
            .await
            .map_err(RevisionUploadError::Unavailable)?;
    }
    let blob = put.map_err(RevisionUploadError::Store)?;
    let still_open = match reservation_is_open(ports.content, &key).await {
        Ok(open) => open,
        Err(error) => {
            let _ = ports.blobs.delete(&key).await;
            return Err(error);
        }
    };
    if !still_open {
        ports
            .blobs
            .delete(&key)
            .await
            .map_err(|error| RevisionUploadError::Store(AttachmentStoreError::Blob(error)))?;
        return Err(RevisionUploadError::NotRevisable);
    }
    Ok(blob)
}

async fn put_upload(
    ports: &StoreAttachmentPorts<'_>,
    key: BlobKey,
    bytes: Vec<u8>,
) -> Result<BlobRef, AttachmentStoreError> {
    ports
        .blobs
        .put(key, bytes)
        .await
        .map_err(AttachmentStoreError::Blob)
}

/// Records an expiring reservation under a fresh key.
async fn reserve_upload(
    ports: &StoreAttachmentPorts<'_>,
    principal_id: Uuid,
    topic_id: Uuid,
    target_material_id: Option<Uuid>,
) -> Result<BlobKey, AttachmentStoreError> {
    let StoreAttachmentPorts {
        content,
        ids,
        clock,
        lifecycle,
        ..
    } = *ports;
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
    Ok(key)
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
/// by an interrupted pass), deletes each blob, proves the key absent from the
/// store (`confirm_key_unretained`; a delete is idempotent, so its success
/// says nothing about which store held the object), then marks it `Reclaimed`.
/// A failed delete, proof or finish leaves the row `Reclaiming` and is
/// reported; a failed claim aborts the pass before any delete.
pub async fn reclaim_expired(
    content: &dyn ContentStorePort,
    blobs: &dyn BlobEraserPort,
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
        if let Err(error) = blobs.confirm_key_unretained(&reservation.key).await {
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
