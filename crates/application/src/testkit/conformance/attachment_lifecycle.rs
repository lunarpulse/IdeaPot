// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! AD-12 attachment lifecycle suite: upload reservations, the commit
//! transition, the commit/cleanup race and daemon cleanup recovery.
//!
//! Runs against any persistence backend through a [`PersistenceHarness`] and
//! any [`BlobEraserPort`]; the transcript names no backend or blob store, so
//! every combination must produce the same text. Time is a testkit fixed
//! clock, crashes are replayed by stopping the cleanup steps part-way, and
//! commit-stage failures use the harness fault hooks.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use async_trait::async_trait;
use ideapot_kernel::{blob::BlobKey, Uuid};

use super::persistence::{batch, CommitStage, PersistenceHarness, PersistencePorts};
use crate::{
    attachment_lifecycle::AttachmentLifecycle,
    canonicalize,
    ports::*,
    services::{
        attachments::{
            reclaim_expired, store_attachment, upload_write_guard_key, StoreAttachmentPorts,
            StoreAttachmentRequest,
        },
        deletion_targets::write_guard_free,
    },
    testkit::determinism_fakes::{FakeClock, FakeId},
    BlobRef, DomainEvent, ExtractionState, InputChannel, MaterialAttachment, PDF_MEDIA_TYPE,
};

/// Suite reservation TTL in milliseconds (60 s).
const TTL_MS: i64 = 60_000;
const TTL_MICROS: i64 = TTL_MS * 1_000;
/// Each scenario starts at its own epoch so a later cleanup pass only ever
/// sees reservations whose assertions are already done.
const EPOCH_MS: i64 = 1_700_000_000_000;
const SCENARIO_SPACING_MS: i64 = 1_000 * TTL_MS;

fn lifecycle() -> AttachmentLifecycle {
    AttachmentLifecycle {
        version: 1,
        reservation_ttl_seconds: 60,
        cleanup_interval_seconds: 1,
        cleanup_batch_size: 100,
    }
}

fn scenario_start_ms(scenario: i64) -> i64 {
    EPOCH_MS + scenario * SCENARIO_SPACING_MS
}

fn pdf(marker: u128) -> Vec<u8> {
    format!("%PDF-1.7\n% attachment lifecycle {marker}\n%%EOF\n").into_bytes()
}

/// Blob store whose deletes always fail: the cleanup delete-failure fault.
struct FailingDeletes<'a>(&'a dyn BlobEraserPort);

#[async_trait]
impl BlobStorePort for FailingDeletes<'_> {
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        self.0.put(key, bytes).await
    }
    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        self.0.get(reference).await
    }
    async fn delete(&self, _key: &BlobKey) -> Result<(), BlobStoreError> {
        Err(BlobStoreError::Storage("injected delete failure".into()))
    }
}

#[async_trait]
impl BlobEraserPort for FailingDeletes<'_> {
    async fn confirm_unretained(&self) -> Result<(), BlobStoreError> {
        self.0.confirm_unretained().await
    }
    async fn confirm_key_unretained(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        self.0.confirm_key_unretained(key).await
    }
}

struct Suite<'a, H: PersistenceHarness> {
    harness: &'a H,
    p: PersistencePorts,
    blobs: &'a dyn BlobEraserPort,
    owner: Uuid,
    topic: Uuid,
    clock: FakeClock,
    ids: FakeId,
    lifecycle: AttachmentLifecycle,
}

impl<H: PersistenceHarness> Suite<'_, H> {
    /// Uploads through the shared path at `at_ms` for the suite principal.
    async fn upload(&self, at_ms: i64, marker: u128) -> BlobRef {
        self.upload_as(at_ms, marker, self.owner, self.topic).await
    }

    async fn upload_as(&self, at_ms: i64, marker: u128, principal: Uuid, topic: Uuid) -> BlobRef {
        self.upload_with(at_ms, marker, principal, topic, None)
            .await
    }

    /// Uploads a revision of `material` through the shared path.
    async fn upload_for(&self, at_ms: i64, marker: u128, material: Uuid) -> BlobRef {
        self.upload_with(at_ms, marker, self.owner, self.topic, Some(material))
            .await
    }

    async fn upload_with(
        &self,
        at_ms: i64,
        marker: u128,
        principal: Uuid,
        topic: Uuid,
        target_material_id: Option<Uuid>,
    ) -> BlobRef {
        self.clock.set_time(at_ms);
        if let Some(target) = target_material_id {
            // A targeted upload is a finished revision put (reserved, put,
            // settled): the product's writer path needs the deletion guard and
            // a topic snapshot, which this suite does not set up.
            let key = BlobKey(self.ids.next_uuid());
            let reserved_at_micros = at_ms * 1_000;
            self.p
                .content
                .reserve_attachment(&AttachmentReservation {
                    key,
                    principal_id: principal,
                    topic_id: topic,
                    state: ReservationState::Reserved,
                    reserved_at_micros,
                    expires_at_micros: reserved_at_micros + TTL_MICROS,
                    target_material_id: Some(target),
                })
                .await
                .expect("attachment_lifecycle: reserve targeted upload");
            return self
                .blobs
                .put(key, pdf(marker))
                .await
                .expect("attachment_lifecycle: put targeted upload");
        }
        store_attachment(
            &StoreAttachmentPorts {
                content: self.p.content.as_ref(),
                blobs: self.blobs,
                ids: &self.ids,
                clock: &self.clock,
                lifecycle: &self.lifecycle,
            },
            StoreAttachmentRequest {
                principal_id: principal,
                topic_id: topic,
                bytes: pdf(marker),
            },
        )
        .await
        .expect("store_attachment")
    }

    /// A batch that commits only the attachment `version` of `material`
    /// (judged at `judged_at`) next to a fresh topic stream, so the only
    /// thing that can refuse it is the reservation of `blob`.
    fn attach_only(
        &self,
        identity: u128,
        material: Uuid,
        version: u64,
        blob: BlobRef,
        judged_at: i64,
    ) -> CommitBatch {
        let opened = Uuid::from_u128(0xA150_0100 + identity);
        let mut candidate = batch(self.owner, identity, &[(opened, 0, 1)]);
        let open = self.open_event(&candidate, opened);
        candidate.events[0].header.payload = canonicalize(&open);
        candidate.events[0].event = open;
        candidate.attachment_writes = vec![AttachmentWrite {
            material_id: material,
            version,
            topic_id: self.topic,
            attachment: attachment(blob),
        }];
        candidate.reservation_judged_at_micros = Some(judged_at);
        candidate
    }

    /// Commits the deletion request of `material` on its own stream.
    async fn request_deletion(&self, identity: u128, material: Uuid) {
        let mut candidate = batch(self.owner, identity, &[(material, 0, 1)]);
        let event = DomainEvent::MaterialDeletionRequested(crate::MaterialDeletionRequested {
            schema_version: 1,
            topic_id: self.topic,
            material_id: material,
            material_version: 1,
            requested_by: self.owner,
        });
        candidate.events[0].header.payload = canonicalize(&event);
        candidate.events[0].event = event;
        self.p
            .commit
            .commit(candidate)
            .await
            .expect("attachment_lifecycle_target: request");
    }

    async fn reclaim_at(&self, at_ms: i64) -> crate::services::attachments::ReclaimReport {
        self.reclaim_with(at_ms, self.blobs).await
    }

    async fn reclaim_with(
        &self,
        at_ms: i64,
        blobs: &dyn BlobEraserPort,
    ) -> crate::services::attachments::ReclaimReport {
        self.clock.set_time(at_ms);
        reclaim_expired(self.p.content.as_ref(), blobs, &self.clock, &self.lifecycle)
            .await
            .expect("reclaim_expired")
    }

    async fn state(&self, key: BlobKey, scenario: &str) -> ReservationState {
        self.p
            .content
            .reservation(&key)
            .await
            .expect(scenario)
            .unwrap_or_else(|| panic!("{scenario}: reservation missing"))
            .state
    }

    async fn blob_present(&self, blob: &BlobRef, scenario: &str) -> bool {
        match self.blobs.get(blob).await {
            Ok(_) => true,
            Err(BlobStoreError::Missing(_)) => false,
            Err(error) => panic!("{scenario}: blob read {error}"),
        }
    }

    /// A `MaterialRegistered` batch for `material` naming `blob`, judged at
    /// `judged_at` (microseconds).
    fn registration(
        &self,
        identity: u128,
        material: Uuid,
        blob: BlobRef,
        judged_at: Option<i64>,
    ) -> CommitBatch {
        let mut candidate = batch(self.owner, identity, &[(material, 0, 1)]);
        let attachment = attachment(blob);
        let event = self.registered_event(&candidate, material, &attachment);
        candidate.events[0].header.payload = canonicalize(&event);
        candidate.events[0].event = event;
        candidate.attachment_writes = vec![AttachmentWrite {
            material_id: material,
            version: 1,
            topic_id: self.topic,
            attachment,
        }];
        candidate.reservation_judged_at_micros = judged_at;
        candidate
    }

    fn registered_event(
        &self,
        candidate: &CommitBatch,
        material: Uuid,
        attachment: &MaterialAttachment,
    ) -> DomainEvent {
        let reference = candidate.content_writes[0].reference.clone();
        DomainEvent::MaterialRegistered(crate::MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: self.topic,
            title: reference.clone(),
            body: reference,
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: crate::MaterialAudience::TopicMembers,
            registered_by: self.owner,
            attachment: Some(attachment.clone()),
            offline: None,
            connector: None,
        })
    }

    fn open_event(&self, candidate: &CommitBatch, topic: Uuid) -> DomainEvent {
        let title = candidate.content_writes[0].reference.clone();
        DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
            topic_id: topic,
            owner_id: self.owner,
            title: title.clone(),
            purpose: title,
        }))
    }

    /// Asserts a rejected registration left no event, attachment or receipt.
    async fn assert_nothing_committed(&self, candidate: &CommitBatch, scenario: &str) {
        for expected in &candidate.expected_versions {
            assert!(
                self.p
                    .reader
                    .load_events(expected.stream_id)
                    .await
                    .expect(scenario)
                    .is_empty(),
                "{scenario}: partial events"
            );
        }
        for write in &candidate.attachment_writes {
            assert_eq!(
                self.p
                    .content
                    .attachment(write.material_id, write.version)
                    .await
                    .expect(scenario),
                None,
                "{scenario}: partial attachment"
            );
        }
        assert!(
            self.p
                .commit
                .lookup_idempotent(
                    &candidate.idempotency.key,
                    candidate.idempotency.request_digest
                )
                .await
                .expect(scenario)
                .is_none(),
            "{scenario}: partial receipt"
        );
    }
}

fn attachment(blob: BlobRef) -> MaterialAttachment {
    MaterialAttachment {
        channel: InputChannel::Pdf,
        blob,
        media_type: PDF_MEDIA_TYPE.into(),
        extraction: ExtractionState::Unconfirmed,
        extraction_issue: None,
    }
}

/// Executes every lifecycle scenario against one fresh persistence store and
/// `blobs`, returning the backend-neutral transcript.
pub async fn run(h: &impl PersistenceHarness, blobs: &dyn BlobEraserPort) -> String {
    let owner = h.fixture_principals()[0];
    let topic = Uuid::from_u128(600);
    let suite = Suite {
        harness: h,
        p: h.fresh().await,
        blobs,
        owner,
        topic,
        clock: FakeClock::new(EPOCH_MS),
        ids: FakeId::new(0, 0xA120_0000),
        lifecycle: lifecycle(),
    };
    let mut open = batch(owner, 601, &[(topic, 0, 1)]);
    let event = suite.open_event(&open, topic);
    open.events[0].header.payload = canonicalize(&event);
    open.events[0].event = event;
    suite
        .p
        .commit
        .commit(open)
        .await
        .expect("attachment_lifecycle: open topic");

    let mut transcript = String::new();
    unexpired(&suite, &mut transcript).await;
    registered(&suite, &mut transcript).await;
    expired(&suite, &mut transcript).await;
    reclaiming(&suite, &mut transcript).await;
    mismatch(&suite, &mut transcript).await;
    race(&suite, &mut transcript).await;
    retry(&suite, &mut transcript).await;
    crash(&suite, &mut transcript).await;
    commit_faults(&suite, &mut transcript).await;
    target(&suite, &mut transcript).await;
    upload_write_guard(&suite, &mut transcript).await;
    unsettled_put(&suite, &mut transcript).await;
    transcript
}

/// A put whose writer never recorded its outcome stays listed for its
/// material, through reclaim and for every backend alike, until the writer
/// settles it; recording and settling are idempotent and an unknown key is a
/// conflict. Only the material's own, non-committed reservations are listed.
async fn unsettled_put<H: PersistenceHarness>(s: &Suite<'_, H>, transcript: &mut String) {
    let start = scenario_start_ms(10);
    let material = Uuid::from_u128(0xA170_0100);
    let other_material = Uuid::from_u128(0xA170_0101);
    let reserve = |key: BlobKey, target: Uuid| AttachmentReservation {
        key,
        principal_id: s.owner,
        topic_id: s.topic,
        state: ReservationState::Reserved,
        reserved_at_micros: start * 1_000,
        expires_at_micros: start * 1_000 + TTL_MICROS,
        target_material_id: Some(target),
    };
    let (dead, settled, other) = (
        BlobKey(Uuid::from_u128(0xA170_0001)),
        BlobKey(Uuid::from_u128(0xA170_0002)),
        BlobKey(Uuid::from_u128(0xA170_0003)),
    );
    for (key, target) in [
        (dead, material),
        (settled, material),
        (other, other_material),
    ] {
        s.p.content
            .reserve_attachment(&reserve(key, target))
            .await
            .expect("attachment_lifecycle_unsettled_put: reserve");
    }
    assert_eq!(
        s.p.content
            .begin_upload_put(&BlobKey(Uuid::from_u128(0xA170_00FF)))
            .await,
        Err(PortError::Conflict),
        "attachment_lifecycle_unsettled_put: an unknown key is a conflict"
    );
    for key in [dead, settled, other] {
        for _ in 0..2 {
            s.p.content
                .begin_upload_put(&key)
                .await
                .expect("attachment_lifecycle_unsettled_put: begin is idempotent");
        }
    }
    for _ in 0..2 {
        s.p.content
            .settle_upload_put(&settled)
            .await
            .expect("attachment_lifecycle_unsettled_put: settle is idempotent");
    }
    let eraser = s.harness.content_eraser().await;
    let listed = eraser
        .unsettled_uploads(material)
        .await
        .expect("attachment_lifecycle_unsettled_put: list");
    assert_eq!(
        listed,
        vec![dead],
        "attachment_lifecycle_unsettled_put: only the material's unsettled put is listed"
    );
    // Reclaiming the expired reservation does not settle the put: the key's
    // absence proves nothing about a put the store may still apply.
    s.reclaim_at(start + TTL_MS).await;
    assert_eq!(
        s.state(dead, "attachment_lifecycle_unsettled_put").await,
        ReservationState::Reclaimed
    );
    assert_eq!(
        eraser
            .unsettled_uploads(material)
            .await
            .expect("attachment_lifecycle_unsettled_put: list after reclaim"),
        vec![dead],
        "attachment_lifecycle_unsettled_put: reclaim keeps the put unsettled"
    );
    transcript.push_str(
        "attachment_lifecycle_unsettled_put: listed_until_settled survives_reclaim unknown_conflict\n",
    );
}

/// The write guard of an upload key blocks the removal pass's probe while a
/// writer holds it and is free again once the writer drops it, however often
/// a probe timed out in between: a timed-out probe leaves no lock behind.
async fn upload_write_guard<H: PersistenceHarness>(s: &Suite<'_, H>, transcript: &mut String) {
    let key = BlobKey(Uuid::from_u128(0xA160_0001));
    for round in 0..2 {
        let writer =
            s.p.commit
                .acquire_command_guard(&upload_write_guard_key(key))
                .await
                .expect("attachment_lifecycle_upload_write_guard: the writer takes the guard");
        assert!(
            !write_guard_free(s.p.commit.as_ref(), key).await,
            "attachment_lifecycle_upload_write_guard: a held guard blocks the probe (round {round})"
        );
        drop(writer);
        assert!(
            write_guard_free(s.p.commit.as_ref(), key).await,
            "attachment_lifecycle_upload_write_guard: a released guard is free, \
             a timed-out probe left no lock behind (round {round})"
        );
    }
    transcript.push_str("attachment_lifecycle_upload_write_guard: held_blocks released_frees\n");
}

/// Before expiry cleanup deletes nothing.
async fn unexpired<H: PersistenceHarness>(s: &Suite<'_, H>, transcript: &mut String) {
    let start = scenario_start_ms(0);
    let blob = s.upload(start, 1).await;
    let reservation =
        s.p.content
            .reservation(&blob.key)
            .await
            .expect("attachment_lifecycle_unexpired: read")
            .expect("attachment_lifecycle_unexpired: reservation recorded");
    assert_eq!(
        reservation,
        AttachmentReservation {
            key: blob.key,
            principal_id: s.owner,
            topic_id: s.topic,
            state: ReservationState::Reserved,
            reserved_at_micros: start * 1_000,
            expires_at_micros: start * 1_000 + TTL_MICROS,
            target_material_id: None,
        },
        "attachment_lifecycle_unexpired: upload reserves before put"
    );
    let report = s.reclaim_at(start + TTL_MS - 1).await;
    assert!(
        report.reclaimed.is_empty() && report.failed.is_empty(),
        "attachment_lifecycle_unexpired: nothing is claimed before expiry"
    );
    assert_eq!(
        s.state(blob.key, "attachment_lifecycle_unexpired").await,
        ReservationState::Reserved
    );
    assert!(
        s.blob_present(&blob, "attachment_lifecycle_unexpired")
            .await,
        "attachment_lifecycle_unexpired: unexpired blob must stay"
    );
    transcript.push_str("attachment_lifecycle_unexpired: reserved nothing_deleted\n");
}

/// A valid reservation commits with the registration and is never cleaned.
async fn registered<H: PersistenceHarness>(s: &Suite<'_, H>, transcript: &mut String) {
    let start = scenario_start_ms(1);
    let blob = s.upload(start, 2).await;
    let material = Uuid::from_u128(610);
    let candidate = s.registration(611, material, blob, Some(start * 1_000 + 1));
    s.p.commit
        .commit(candidate)
        .await
        .expect("attachment_lifecycle_register: commit");
    assert_eq!(
        s.state(blob.key, "attachment_lifecycle_register").await,
        ReservationState::Committed,
        "attachment_lifecycle_register: commit turns the reservation committed"
    );
    assert_eq!(
        s.p.content
            .attachment(material, 1)
            .await
            .expect("attachment_lifecycle_register: attachment"),
        Some(attachment(blob))
    );
    let report = s.reclaim_at(start + 2 * TTL_MS).await;
    assert!(
        !report.reclaimed.contains(&blob.key),
        "attachment_lifecycle_register: committed reservations are never claimed"
    );
    assert_eq!(
        s.state(blob.key, "attachment_lifecycle_register").await,
        ReservationState::Committed
    );
    assert!(
        s.blob_present(&blob, "attachment_lifecycle_register").await,
        "attachment_lifecycle_register: committed blob must stay"
    );
    transcript.push_str("attachment_lifecycle_register: committed cleanup_keeps_blob\n");
}

/// A commit judged at or after expiry conflicts and writes nothing.
async fn expired<H: PersistenceHarness>(s: &Suite<'_, H>, transcript: &mut String) {
    let start = scenario_start_ms(2);
    let blob = s.upload(start, 3).await;
    let candidate = s.registration(
        621,
        Uuid::from_u128(620),
        blob,
        Some(start * 1_000 + TTL_MICROS),
    );
    assert_eq!(
        s.p.commit.commit(candidate.clone()).await,
        Err(PortError::Conflict),
        "attachment_lifecycle_expired: expired reservation must conflict"
    );
    s.assert_nothing_committed(&candidate, "attachment_lifecycle_expired")
        .await;
    assert_eq!(
        s.state(blob.key, "attachment_lifecycle_expired").await,
        ReservationState::Reserved
    );
    transcript.push_str("attachment_lifecycle_expired: conflict atomic\n");
}

/// Once cleanup claimed a reservation, even an in-time commit conflicts and
/// cleanup removes the blob.
async fn reclaiming<H: PersistenceHarness>(s: &Suite<'_, H>, transcript: &mut String) {
    let start = scenario_start_ms(3);
    let blob = s.upload(start, 4).await;
    let claimed =
        s.p.content
            .claim_expired_reservations(start * 1_000 + TTL_MICROS, 100)
            .await
            .expect("attachment_lifecycle_reclaiming: claim");
    assert!(
        claimed
            .iter()
            .any(|r| r.key == blob.key && r.state == ReservationState::Reclaiming),
        "attachment_lifecycle_reclaiming: expired reservation is claimed"
    );
    let candidate = s.registration(631, Uuid::from_u128(630), blob, Some(start * 1_000 + 1));
    assert_eq!(
        s.p.commit.commit(candidate.clone()).await,
        Err(PortError::Conflict),
        "attachment_lifecycle_reclaiming: a claimed reservation must conflict"
    );
    s.assert_nothing_committed(&candidate, "attachment_lifecycle_reclaiming")
        .await;
    let report = s.reclaim_at(start + TTL_MS).await;
    assert!(report.reclaimed.contains(&blob.key));
    assert_eq!(
        s.state(blob.key, "attachment_lifecycle_reclaiming").await,
        ReservationState::Reclaimed
    );
    assert!(
        !s.blob_present(&blob, "attachment_lifecycle_reclaiming")
            .await,
        "attachment_lifecycle_reclaiming: reclaimed blob is deleted"
    );
    transcript.push_str("attachment_lifecycle_reclaiming: conflict blob_deleted reclaimed\n");
}

/// No reservation, another principal's, another topic's, or no judgment
/// time: all conflict and leave the reservations reserved.
async fn mismatch<H: PersistenceHarness>(s: &Suite<'_, H>, transcript: &mut String) {
    let start = scenario_start_ms(4);
    let judged = Some(start * 1_000 + 1);
    let unreserved = s
        .blobs
        .put(BlobKey(Uuid::from_u128(0xA130_0001)), pdf(5))
        .await
        .expect("attachment_lifecycle_mismatch: put");
    let other_principal = s
        .upload_as(start, 6, Uuid::from_u128(0xA130_0002), s.topic)
        .await;
    let other_topic = s
        .upload_as(start, 7, s.owner, Uuid::from_u128(0xA130_0003))
        .await;
    let undated = s.upload(start, 8).await;
    for (identity, blob, judged_at) in [
        (641, unreserved, judged),
        (642, other_principal, judged),
        (643, other_topic, judged),
        (644, undated, None),
    ] {
        let candidate = s.registration(identity, Uuid::from_u128(identity + 100), blob, judged_at);
        assert_eq!(
            s.p.commit.commit(candidate.clone()).await,
            Err(PortError::Conflict),
            "attachment_lifecycle_mismatch: {identity} must conflict"
        );
        s.assert_nothing_committed(&candidate, "attachment_lifecycle_mismatch")
            .await;
    }
    assert_eq!(
        s.p.content
            .reservation(&unreserved.key)
            .await
            .expect("attachment_lifecycle_mismatch: read"),
        None
    );
    for blob in [other_principal, other_topic, undated] {
        assert_eq!(
            s.state(blob.key, "attachment_lifecycle_mismatch").await,
            ReservationState::Reserved
        );
    }
    transcript
        .push_str("attachment_lifecycle_mismatch: missing principal topic undated conflict\n");
}

/// Commit and cleanup claim on the expiry boundary: exactly one wins, both
/// in either fixed order and when started together.
async fn race<H: PersistenceHarness>(s: &Suite<'_, H>, transcript: &mut String) {
    let start = scenario_start_ms(5);
    let expires = start * 1_000 + TTL_MICROS;
    // Commit first: the claim passes the committed row by.
    let first = s.upload(start, 9).await;
    s.p.commit
        .commit(s.registration(651, Uuid::from_u128(650), first, Some(expires - 1)))
        .await
        .expect("attachment_lifecycle_race: commit first");
    let claimed =
        s.p.content
            .claim_expired_reservations(expires, 100)
            .await
            .expect("attachment_lifecycle_race: claim after commit");
    assert!(!claimed.iter().any(|r| r.key == first.key));
    assert_eq!(
        s.state(first.key, "attachment_lifecycle_race").await,
        ReservationState::Committed
    );
    // Claim first: the in-time commit conflicts.
    let second = s.upload(start, 10).await;
    let claimed =
        s.p.content
            .claim_expired_reservations(expires, 100)
            .await
            .expect("attachment_lifecycle_race: claim first");
    assert!(claimed.iter().any(|r| r.key == second.key));
    assert_eq!(
        s.p.commit
            .commit(s.registration(653, Uuid::from_u128(652), second, Some(expires - 1)))
            .await,
        Err(PortError::Conflict),
        "attachment_lifecycle_race: commit after claim must conflict"
    );
    s.reclaim_at(start + TTL_MS).await;
    // Started together.
    for round in 0..4_u128 {
        let blob = s.upload(start, 11 + round).await;
        let material = Uuid::from_u128(660 + 2 * round);
        let candidate = s.registration(661 + 2 * round, material, blob, Some(expires - 1));
        let gate = Arc::new(tokio::sync::Barrier::new(2));
        let commit = {
            let (port, gate) = (s.p.commit.clone(), gate.clone());
            tokio::spawn(async move {
                gate.wait().await;
                port.commit(candidate).await
            })
        };
        let claim = {
            let (port, gate) = (s.p.content.clone(), gate.clone());
            tokio::spawn(async move {
                gate.wait().await;
                port.claim_expired_reservations(expires, 100).await
            })
        };
        let committed = commit
            .await
            .expect("attachment_lifecycle_race: commit task");
        let claimed = claim
            .await
            .expect("attachment_lifecycle_race: claim task")
            .expect("attachment_lifecycle_race: concurrent claim");
        let claim_won = claimed.iter().any(|r| r.key == blob.key);
        match committed {
            Ok(_) => assert!(!claim_won, "attachment_lifecycle_race: both won"),
            Err(PortError::Conflict) => assert!(claim_won, "attachment_lifecycle_race: none won"),
            Err(error) => panic!("attachment_lifecycle_race: commit {error:?}"),
        }
        s.reclaim_at(start + TTL_MS).await;
        let (state, present) = (
            s.state(blob.key, "attachment_lifecycle_race").await,
            s.blob_present(&blob, "attachment_lifecycle_race").await,
        );
        if claim_won {
            assert_eq!((state, present), (ReservationState::Reclaimed, false));
        } else {
            assert_eq!((state, present), (ReservationState::Committed, true));
        }
    }
    transcript
        .push_str("attachment_lifecycle_race: commit_first claim_first concurrent exactly_one\n");
}

/// The same command retried with the same file under a new upload key
/// replays the original receipt and `BlobRef`; the new upload expires unused
/// and cleanup reclaims it.
async fn retry<H: PersistenceHarness>(s: &Suite<'_, H>, transcript: &mut String) {
    let start = scenario_start_ms(6);
    let material = Uuid::from_u128(670);
    let original = s.upload(start, 15).await;
    let first = s.registration(671, material, original, Some(start * 1_000 + 1));
    let receipt =
        s.p.commit
            .commit(first.clone())
            .await
            .expect("attachment_lifecycle_retry: first commit");
    let reupload = s.upload(start + 1, 15).await;
    assert_ne!(reupload.key, original.key);
    assert_eq!(
        (reupload.digest, reupload.size_bytes),
        (original.digest, original.size_bytes)
    );
    // Same command and request digest; only the upload key differs.
    let mut again = first.clone();
    let retried = attachment(reupload);
    let event = s.registered_event(&again, material, &retried);
    again.events[0].header.payload = canonicalize(&event);
    again.events[0].event = event;
    again.attachment_writes[0].attachment = retried;
    again.reservation_judged_at_micros = Some(start * 1_000 + 2_000);
    assert_eq!(
        s.p.commit
            .commit(again)
            .await
            .expect("attachment_lifecycle_retry: retry"),
        receipt,
        "attachment_lifecycle_retry: retry replays the original receipt"
    );
    assert_eq!(
        s.p.content
            .attachment(material, 1)
            .await
            .expect("attachment_lifecycle_retry: attachment"),
        Some(attachment(original)),
        "attachment_lifecycle_retry: retry keeps the original BlobRef"
    );
    assert_eq!(
        s.state(reupload.key, "attachment_lifecycle_retry").await,
        ReservationState::Reserved
    );
    let report = s.reclaim_at(start + 1 + TTL_MS).await;
    assert!(report.reclaimed.contains(&reupload.key));
    assert!(
        !s.blob_present(&reupload, "attachment_lifecycle_retry")
            .await
    );
    assert!(
        s.blob_present(&original, "attachment_lifecycle_retry")
            .await
    );
    assert_eq!(
        s.state(original.key, "attachment_lifecycle_retry").await,
        ReservationState::Committed
    );
    transcript
        .push_str("attachment_lifecycle_retry: replays_receipt_and_blob unused_upload_reclaimed\n");
}

/// Cleanup recovers from every interruption point: before the put, after the
/// claim, after the delete, and a failing delete.
async fn crash<H: PersistenceHarness>(s: &Suite<'_, H>, transcript: &mut String) {
    let start = scenario_start_ms(7);
    let expired_ms = start + TTL_MS;
    // Reserved, then the upload process died before the put.
    let before_put = BlobKey(Uuid::from_u128(0xA140_0001));
    s.p.content
        .reserve_attachment(&AttachmentReservation {
            key: before_put,
            principal_id: s.owner,
            topic_id: s.topic,
            state: ReservationState::Reserved,
            reserved_at_micros: start * 1_000,
            expires_at_micros: start * 1_000 + TTL_MICROS,
            target_material_id: None,
        })
        .await
        .expect("attachment_lifecycle_crash: reserve");
    // Claimed, then cleanup died before the delete.
    let after_claim = s.upload(start, 20).await;
    // Claimed and deleted, then cleanup died before the finish.
    let after_delete = s.upload(start, 21).await;
    let claimed =
        s.p.content
            .claim_expired_reservations(expired_ms * 1_000, 100)
            .await
            .expect("attachment_lifecycle_crash: interrupted claim");
    for key in [before_put, after_claim.key, after_delete.key] {
        assert!(claimed.iter().any(|r| r.key == key));
        assert_eq!(
            s.state(key, "attachment_lifecycle_crash").await,
            ReservationState::Reclaiming,
            "attachment_lifecycle_crash: the claim is durable"
        );
    }
    s.blobs
        .delete(&after_delete.key)
        .await
        .expect("attachment_lifecycle_crash: interrupted delete");
    assert!(
        s.blob_present(&after_claim, "attachment_lifecycle_crash")
            .await
    );
    let report = s.reclaim_at(expired_ms).await;
    for key in [before_put, after_claim.key, after_delete.key] {
        assert!(
            report.reclaimed.contains(&key),
            "attachment_lifecycle_crash: the next pass finishes every interrupted row"
        );
        assert_eq!(
            s.state(key, "attachment_lifecycle_crash").await,
            ReservationState::Reclaimed
        );
    }
    assert!(
        !s.blob_present(&after_claim, "attachment_lifecycle_crash")
            .await
    );
    assert!(
        s.p.content.finish_reclaim(&before_put).await.is_ok(),
        "attachment_lifecycle_crash: finishing a reclaimed row is idempotent"
    );
    // A failing delete leaves the row reclaiming and reports it.
    let failing = s.upload(expired_ms, 22).await;
    let report = s
        .reclaim_with(expired_ms + TTL_MS, &FailingDeletes(s.blobs))
        .await;
    assert!(report.failed.iter().any(|(key, _)| *key == failing.key));
    assert!(!report.reclaimed.contains(&failing.key));
    assert_eq!(
        s.state(failing.key, "attachment_lifecycle_crash").await,
        ReservationState::Reclaiming
    );
    assert!(s.blob_present(&failing, "attachment_lifecycle_crash").await);
    let report = s.reclaim_at(expired_ms + TTL_MS).await;
    assert!(report.reclaimed.contains(&failing.key));
    assert!(!s.blob_present(&failing, "attachment_lifecycle_crash").await);
    // Finishing a row cleanup never claimed is refused.
    let live = s.upload(expired_ms + TTL_MS, 23).await;
    assert_eq!(
        s.p.content.finish_reclaim(&live.key).await,
        Err(PortError::Conflict)
    );
    transcript.push_str(
        "attachment_lifecycle_crash: before_put after_claim after_delete delete_failure reclaimed\n",
    );
}

/// An upload that names its material is linked to it: a deletion request for
/// that material moves the still-reserved upload to reclaiming (a later
/// revision commit conflicts) in the request's own commit, while another
/// material's and an untargeted upload commit normally. A commit that
/// attaches an upload to another material than its target conflicts.
async fn target<H: PersistenceHarness>(s: &Suite<'_, H>, transcript: &mut String) {
    let start = scenario_start_ms(9);
    let judged = start * 1_000 + 1;
    let material = Uuid::from_u128(0xA150_0001);
    let other = Uuid::from_u128(0xA150_0002);
    let wrong = Uuid::from_u128(0xA150_0003);
    let untargeted_material = Uuid::from_u128(0xA150_0004);
    let revision = s.upload_for(start, 40, material).await;
    let for_other = s.upload_for(start, 41, other).await;
    let untargeted = s.upload(start, 42).await;
    let misattached = s.upload_for(start, 43, material).await;
    // The registrant's upload under another topic that names the material.
    let other_topic = Uuid::from_u128(0xA150_0005);
    let cross_topic = s
        .upload_with(start, 44, s.owner, other_topic, Some(material))
        .await;

    // The link round trip.
    for (blob, linked) in [
        (cross_topic, Some(material)),
        (revision, Some(material)),
        (for_other, Some(other)),
        (untargeted, None),
        (misattached, Some(material)),
    ] {
        let reservation =
            s.p.content
                .reservation(&blob.key)
                .await
                .expect("attachment_lifecycle_target: read")
                .expect("attachment_lifecycle_target: reservation recorded");
        assert_eq!(reservation.target_material_id, linked);
        assert_eq!(reservation.state, ReservationState::Reserved);
    }
    let eraser = s.harness.content_eraser().await;
    let listed = |uploads: Vec<AttachmentReservation>| {
        let mut keys: Vec<Uuid> = uploads.iter().map(|upload| upload.key.0).collect();
        keys.sort();
        keys
    };
    let mut expected = vec![revision.key.0, misattached.key.0, cross_topic.key.0];
    expected.sort();
    assert_eq!(
        listed(
            eraser
                .reserved_uploads(material)
                .await
                .expect("attachment_lifecycle_target: list")
        ),
        expected,
        "attachment_lifecycle_target: a material lists its own non-committed uploads only"
    );
    assert!(
        eraser
            .reserved_uploads(wrong)
            .await
            .expect("attachment_lifecycle_target: list")
            .is_empty(),
        "attachment_lifecycle_target: a material nobody uploaded for lists nothing"
    );

    // A reservation targeted at one material never commits for another.
    let candidate = s.attach_only(701, wrong, 1, misattached, judged);
    assert_eq!(
        s.p.commit.commit(candidate.clone()).await,
        Err(PortError::Conflict),
        "attachment_lifecycle_target: a target mismatch must conflict"
    );
    s.assert_nothing_committed(&candidate, "attachment_lifecycle_target")
        .await;
    assert_eq!(
        s.state(misattached.key, "attachment_lifecycle_target")
            .await,
        ReservationState::Reserved
    );

    // The request flips the material's uploads and only those.
    s.request_deletion(702, material).await;
    for blob in [revision, misattached] {
        assert_eq!(
            s.state(blob.key, "attachment_lifecycle_target").await,
            ReservationState::Reclaiming,
            "attachment_lifecycle_target: the request claims the material's uploads"
        );
    }
    for blob in [for_other, untargeted, cross_topic] {
        assert_eq!(
            s.state(blob.key, "attachment_lifecycle_target").await,
            ReservationState::Reserved,
            "attachment_lifecycle_target: no collateral reservation moves, \
             not even one of another topic that names the material"
        );
    }
    assert_eq!(
        listed(
            eraser
                .reserved_uploads(material)
                .await
                .expect("attachment_lifecycle_target: list")
        ),
        expected,
        "attachment_lifecycle_target: the request keeps naming the claimed uploads"
    );

    // The revision commit is refused; the controls commit.
    let candidate = s.attach_only(703, material, 2, revision, judged);
    assert_eq!(
        s.p.commit.commit(candidate.clone()).await,
        Err(PortError::Conflict),
        "attachment_lifecycle_target: a revision after the request must conflict"
    );
    s.assert_nothing_committed(&candidate, "attachment_lifecycle_target")
        .await;
    s.p.commit
        .commit(s.attach_only(704, other, 1, for_other, judged))
        .await
        .expect("attachment_lifecycle_target: another material's upload commits");
    s.p.commit
        .commit(s.attach_only(705, untargeted_material, 1, untargeted, judged))
        .await
        .expect("attachment_lifecycle_target: an untargeted upload commits");
    for blob in [for_other, untargeted] {
        assert_eq!(
            s.state(blob.key, "attachment_lifecycle_target").await,
            ReservationState::Committed
        );
        assert!(
            s.blob_present(&blob, "attachment_lifecycle_target").await,
            "attachment_lifecycle_target: the other attachments' bytes stay"
        );
    }
    assert!(
        eraser
            .reserved_uploads(other)
            .await
            .expect("attachment_lifecycle_target: list")
            .is_empty(),
        "attachment_lifecycle_target: a committed upload is a ledger revision, not listed"
    );

    // Cleanup claims what the request flipped, deletes it without any proof
    // and marks it reclaimed; the request still names those keys, so the
    // removal pass can prove them absent after a write that landed later.
    let report = s.reclaim_at(start + TTL_MS).await;
    for blob in [revision, misattached] {
        assert!(
            report.reclaimed.contains(&blob.key),
            "attachment_lifecycle_target: cleanup reclaims a flipped upload"
        );
        assert_eq!(
            s.state(blob.key, "attachment_lifecycle_target").await,
            ReservationState::Reclaimed
        );
    }
    assert_eq!(
        listed(
            eraser
                .reserved_uploads(material)
                .await
                .expect("attachment_lifecycle_target: list")
        ),
        expected,
        "attachment_lifecycle_target: a reclaimed upload is still named by the request"
    );
    transcript.push_str(
        "attachment_lifecycle_target: linked listed mismatch_conflict request_claims revision_conflict controls_commit reclaimed_still_listed\n",
    );
}

/// A registration failing at any commit stage keeps its reservation
/// reserved and commits on retry.
async fn commit_faults<H: PersistenceHarness>(s: &Suite<'_, H>, transcript: &mut String) {
    let start = scenario_start_ms(8);
    let stages = [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ];
    for (index, stage) in (0_u128..).zip(stages) {
        let blob = s.upload(start, 30 + index).await;
        let opened = Uuid::from_u128(680 + 2 * index);
        let material = Uuid::from_u128(681 + 2 * index);
        // Opening a topic in the same batch reaches every commit stage.
        let mut candidate = batch(s.owner, 690 + index, &[(opened, 0, 1), (material, 0, 1)]);
        let open = s.open_event(&candidate, opened);
        let registered = s.registered_event(&candidate, material, &attachment(blob));
        candidate.events[0].header.payload = canonicalize(&open);
        candidate.events[0].event = open;
        candidate.events[1].header.payload = canonicalize(&registered);
        candidate.events[1].event = registered;
        candidate.attachment_writes = vec![AttachmentWrite {
            material_id: material,
            version: 1,
            topic_id: s.topic,
            attachment: attachment(blob),
        }];
        candidate.reservation_judged_at_micros = Some(start * 1_000 + 1);
        s.harness.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                s.p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "attachment_lifecycle_fault: {stage:?} must be unavailable"
        );
        s.assert_nothing_committed(&candidate, "attachment_lifecycle_fault")
            .await;
        assert_eq!(
            s.state(blob.key, "attachment_lifecycle_fault").await,
            ReservationState::Reserved,
            "attachment_lifecycle_fault: {stage:?} must keep the reservation"
        );
        s.p.commit
            .commit(candidate)
            .await
            .expect("attachment_lifecycle_fault: retry");
        assert_eq!(
            s.state(blob.key, "attachment_lifecycle_fault").await,
            ReservationState::Committed
        );
    }
    transcript
        .push_str("attachment_lifecycle_fault: every_stage unavailable reserved_kept recovered\n");
}
