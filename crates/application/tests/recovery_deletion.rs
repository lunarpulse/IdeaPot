// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! A backup taken before a deletion request, restored (8.7): the replay writes
//! the request back, the removal pass takes the stored text and the file bytes
//! of every revision out of the restored stores again, and the deletion head of
//! the recovery record gates which records may open the copy.
//!
//! A request the restored ledger lacks is applied only when the record proves
//! its ledger commit succeeded (8.14): an effect with a `RequestAccepted`
//! receipt is applied, one with only a `RequestRejected` receipt is a noop and
//! one with neither is unproven, which stops the restore before it writes or
//! erases anything.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use ideapot_application::recovery::{EffectKind, RecordHead, RecoveryEffect, Segment};
use ideapot_application::recovery_erasure::{
    count_unerased, erase_restored, pending_total, restore_apply, RestoredErasurePorts,
};
use ideapot_application::recovery_replay::{
    confirm_deletions, count_pending, count_unproven, gate, replay, verify_segments, GateError,
    Reflected, ReplayError, ReplayPorts, ReplayReport, VerifiedRecord,
};
use ideapot_application::recovery_resolve::{resolve_unproven, Resolution};
use ideapot_application::testkit::{
    blob_memory::MemoryBlobStore,
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
    recovery_memory::MemoryRecoveryRecord,
};
use ideapot_application::*;

use deletion_common::blobs::{key, payload, pdf};
use deletion_common::contents::reference;
use deletion_common::ids::id;
use deletion_common::people::person;

mod deletion_common {
    pub mod blobs;
    pub mod contents;
    pub mod ids;
    pub mod people;
}

const OWNER: u128 = 1;

/// The stored text ids of material `number` with `versions` versions: the
/// title and the first body, then one body per revision.
fn text_refs(number: u128, versions: usize) -> Vec<u128> {
    let base = 0xA100 + number * 10;
    let mut refs = vec![base + 1, base + 2];
    refs.extend((1..versions).map(|index| base + 3 + 2 * index as u128));
    refs
}

fn deletion_effect(topic: Uuid, material: Uuid, cause: Uuid) -> RecoveryEffect {
    RecoveryEffect {
        kind: EffectKind::MaterialDeletionRequested,
        topic_id: Some(topic),
        share_id: None,
        member_id: None,
        material_id: Some(material),
        account_id: None,
        grant_id: None,
        provider: None,
        purpose: None,
        actor_id: Some(id(OWNER)),
        cause_event_id: cause,
        cause_position: None,
        recorded_at: 1,
    }
}

/// A deletion request the record proves was accepted: its effect and the
/// receipt of its ledger commit.
fn accepted_deletion(topic: Uuid, material: Uuid, cause: Uuid) -> Vec<RecoveryEffect> {
    let effect = deletion_effect(topic, material, cause);
    let receipt = RecoveryEffect::accepted_for(&effect);
    vec![effect, receipt]
}

fn withdrawal_effect(topic: Uuid, material: Uuid, cause: Uuid) -> RecoveryEffect {
    RecoveryEffect {
        kind: EffectKind::MaterialWithdrawn,
        ..deletion_effect(topic, material, cause)
    }
}

fn stop_effect(topic: Uuid, share: Uuid, cause: Uuid) -> RecoveryEffect {
    RecoveryEffect {
        kind: EffectKind::ShareStopped,
        material_id: None,
        share_id: Some(share),
        ..deletion_effect(topic, Uuid::nil(), cause)
    }
}

/// A restored memory database: a topic, the materials a test registers, and
/// replay ids disjoint from the fixture's.
struct World {
    store: Arc<MemoryCommitPort>,
    topic: Uuid,
    fixture: AtomicU64,
    replay_ids: FakeId,
    replay_clock: FakeClock,
}

impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let ids = FakeId::new(1, 1);
        let clock = FakeClock::new(1_000);
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &clock,
            &person(OWNER),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Topic".into(),
                purpose: "Purpose".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        Self {
            store,
            topic,
            fixture: AtomicU64::new(0),
            replay_ids: FakeId::new(5_000, 5_000),
            replay_clock: FakeClock::new(9_000),
        }
    }

    fn replay_ports(&self) -> ReplayPorts<'_> {
        ReplayPorts {
            commit: self.store.as_ref(),
            ledger: self.store.as_ref(),
            approvals: self.store.as_ref(),
            ids: &self.replay_ids,
            clock: &self.replay_clock,
        }
    }

    fn erasure<'a>(
        &'a self,
        text: &'a dyn ContentEraserPort,
        blobs: Option<&'a dyn BlobEraserPort>,
    ) -> RestoredErasurePorts<'a> {
        RestoredErasurePorts {
            replay: self.replay_ports(),
            workbench: self.store.as_ref(),
            sessions: self.store.as_ref(),
            text,
            blobs,
        }
    }

    fn events_of(&self, stream: Uuid) -> Vec<RecordedDomainEvent> {
        self.store
            .events()
            .into_iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .collect()
    }

    fn total_events(&self) -> usize {
        self.store.events().len()
    }

    async fn text(&self, content: u128) -> Option<String> {
        self.store.get(&reference(content)).await.unwrap()
    }

    async fn append_event(
        &self,
        event_id: Uuid,
        stream: Uuid,
        event: DomainEvent,
        writes: Vec<ContentWrite>,
    ) {
        let n = u128::from(self.fixture.fetch_add(1, Ordering::SeqCst));
        let version = self.events_of(stream).len() as u64;
        self.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version,
                }],
                events: vec![RecordedDomainEvent {
                    header: ideapot_kernel::hashchain::EventHeader {
                        schema_version: 1,
                        event_id,
                        causation_id: id(0xdead),
                        correlation_id: id(0xdead),
                        actor: person(OWNER).actor,
                        recorded_at: 1,
                        stream_id: stream,
                        payload: canonicalize(&event),
                    },
                    event,
                }],
                content_writes: writes,
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "Fixture".into(),
                        scope_marker: stream.to_string(),
                        key: id(0xF000_0000 + n),
                    },
                    request_digest: [0; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .unwrap();
    }

    /// Registers a material as a stored event says it was: a file whose first
    /// version holds `blobs[0]`, then one revision per further blob, each its
    /// own key. No blobs registers a text material.
    async fn register(&self, number: u128, blobs: &[BlobRef]) -> Uuid {
        let material = id(0xA000 + number);
        let base = 0xA100 + number * 10;
        let event_id = |n: u128| id(0xE000_0000 + number * 100 + n);
        self.append_event(
            event_id(0),
            material,
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                material_id: material,
                topic_id: self.topic,
                title: reference(base + 1),
                body: reference(base + 2),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: MaterialAudience::TopicMembers,
                registered_by: id(OWNER),
                attachment: blobs.first().copied().map(pdf),
                offline: None,
                connector: None,
            }),
            vec![
                ContentWrite {
                    reference: reference(base + 1),
                    body: format!("Title {number}"),
                },
                ContentWrite {
                    reference: reference(base + 2),
                    body: format!("Text of {number}"),
                },
            ],
        )
        .await;
        for (index, blob) in blobs.iter().enumerate().skip(1) {
            let revision = base + 3 + 2 * index as u128;
            self.append_event(
                event_id(index as u128),
                material,
                DomainEvent::MaterialRevised(MaterialRevised {
                    schema_version: 1,
                    material_id: material,
                    topic_id: self.topic,
                    version: index as u64 + 1,
                    body: reference(revision),
                    reason: reference(revision + 1),
                    revised_by: id(OWNER),
                    attachment: Some(pdf(*blob)),
                    connector: None,
                }),
                vec![
                    ContentWrite {
                        reference: reference(revision),
                        body: format!("Text of {number} revision {index}"),
                    },
                    ContentWrite {
                        reference: reference(revision + 1),
                        body: "Edit".into(),
                    },
                ],
            )
            .await;
        }
        material
    }

    /// A deletion request that is already in the restored ledger, as its own
    /// event `event_id` (the cause a recovery effect would name).
    async fn request(&self, material: Uuid, event_id: Uuid) {
        self.append_event(
            event_id,
            material,
            DomainEvent::MaterialDeletionRequested(MaterialDeletionRequested {
                schema_version: 1,
                topic_id: self.topic,
                material_id: material,
                material_version: 1,
                requested_by: id(OWNER),
            }),
            Vec::new(),
        )
        .await;
    }
}

/// A blob store that fails a delete or a read, cannot show its retention
/// settings, or shows a version under a key or no readable history of it, on
/// demand.
#[derive(Default)]
struct Faulty {
    inner: MemoryBlobStore,
    fail_delete: AtomicBool,
    fail_get: AtomicBool,
    retention_unreadable: AtomicBool,
    /// Every key's history shows a version or delete marker.
    key_retained: AtomicBool,
    /// Every key's history cannot be read to the end.
    key_history_unreadable: AtomicBool,
    /// The next this many key proofs succeed, then the two flags above apply
    /// again: the removal pass proves its keys, a later read does not.
    key_proofs_ok: AtomicUsize,
    /// The next retention check succeeds once, then `retention_unreadable`
    /// applies again: the removal pass confirms, a later read does not.
    retention_ok_once: AtomicBool,
}

impl Faulty {
    fn heal(&self) {
        self.fail_delete.store(false, Ordering::SeqCst);
        self.fail_get.store(false, Ordering::SeqCst);
        self.retention_unreadable.store(false, Ordering::SeqCst);
        self.retention_ok_once.store(false, Ordering::SeqCst);
        self.key_retained.store(false, Ordering::SeqCst);
        self.key_history_unreadable.store(false, Ordering::SeqCst);
        self.key_proofs_ok.store(0, Ordering::SeqCst);
    }
}

#[async_trait]
impl BlobStorePort for Faulty {
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        self.inner.put(key, bytes).await
    }

    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        if self.fail_get.load(Ordering::SeqCst) {
            return Err(BlobStoreError::Storage("injected read failure".into()));
        }
        self.inner.get(reference).await
    }

    async fn delete(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        if self.fail_delete.load(Ordering::SeqCst) {
            return Err(BlobStoreError::Storage("injected delete failure".into()));
        }
        self.inner.delete(key).await
    }
}

#[async_trait]
impl BlobEraserPort for Faulty {
    async fn confirm_key_unretained(&self, _key: &BlobKey) -> Result<(), BlobStoreError> {
        let proven_once = self
            .key_proofs_ok
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(1)
            })
            .is_ok();
        if proven_once {
            return Ok(());
        }
        if self.key_history_unreadable.load(Ordering::SeqCst) {
            return Err(BlobStoreError::Storage("injected history failure".into()));
        }
        if self.key_retained.load(Ordering::SeqCst) {
            return Err(BlobStoreError::Integrity(
                "injected version under the key".into(),
            ));
        }
        Ok(())
    }

    async fn confirm_unretained(&self) -> Result<(), BlobStoreError> {
        if self.retention_ok_once.swap(false, Ordering::SeqCst) {
            return Ok(());
        }
        if self.retention_unreadable.load(Ordering::SeqCst) {
            return Err(BlobStoreError::Storage("injected retention failure".into()));
        }
        Ok(())
    }
}

/// The restored content store with a removal that can be made to fail.
struct FlakyText {
    inner: Arc<MemoryCommitPort>,
    fail_erase: AtomicBool,
}

#[async_trait]
impl ContentStorePort for FlakyText {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        self.inner.get(reference).await
    }

    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        self.inner.attachment(material_id, version).await
    }

    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        self.inner.reserve_attachment(reservation).await
    }

    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.inner
            .claim_expired_reservations(now_micros, limit)
            .await
    }

    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        self.inner.finish_reclaim(key).await
    }

    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        self.inner.reservation(key).await
    }
}

#[async_trait]
impl ContentEraserPort for FlakyText {
    async fn erase(
        &self,
        cause_event_id: Uuid,
        references: &[ContentRef],
    ) -> Result<(), PortError> {
        if self.fail_erase.load(Ordering::SeqCst) {
            return Err(PortError::Unavailable("injected erase failure".into()));
        }
        self.inner.erase(cause_event_id, references).await
    }

    async fn answer_receipt_bodies(
        &self,
        references: &[ContentRef],
    ) -> Result<Vec<ContentRef>, PortError> {
        self.inner.answer_receipt_bodies(references).await
    }

    async fn erased(&self, references: &[ContentRef]) -> Result<Vec<ErasedContent>, PortError> {
        self.inner.erased(references).await
    }

    async fn reserved_uploads(
        &self,
        material_id: Uuid,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.inner.reserved_uploads(material_id).await
    }
}

/// A content store whose reservations cannot be read.
struct BlindUploads {
    inner: Arc<MemoryCommitPort>,
}

#[async_trait]
impl ContentStorePort for BlindUploads {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        self.inner.get(reference).await
    }

    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        self.inner.attachment(material_id, version).await
    }

    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        self.inner.reserve_attachment(reservation).await
    }

    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.inner
            .claim_expired_reservations(now_micros, limit)
            .await
    }

    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        self.inner.finish_reclaim(key).await
    }

    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        self.inner.reservation(key).await
    }
}

#[async_trait]
impl ContentEraserPort for BlindUploads {
    async fn erase(
        &self,
        cause_event_id: Uuid,
        references: &[ContentRef],
    ) -> Result<(), PortError> {
        self.inner.erase(cause_event_id, references).await
    }

    async fn answer_receipt_bodies(
        &self,
        references: &[ContentRef],
    ) -> Result<Vec<ContentRef>, PortError> {
        self.inner.answer_receipt_bodies(references).await
    }

    async fn erased(&self, references: &[ContentRef]) -> Result<Vec<ErasedContent>, PortError> {
        self.inner.erased(references).await
    }

    async fn reserved_uploads(
        &self,
        _material_id: Uuid,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        Err(PortError::Unavailable(
            "injected reservation read failure".into(),
        ))
    }
}

/// Material M with two file revisions under different keys and an unrelated
/// material U with its own file, every blob stored, and a recovery effect (with
/// the receipt of its accepted commit) for M's deletion whose request the
/// restored ledger does not hold yet.
struct Case {
    w: World,
    blobs: Arc<Faulty>,
    m: Uuid,
    first: BlobRef,
    second: BlobRef,
    unrelated: BlobRef,
    unrelated_bytes: Vec<u8>,
    effects: Vec<RecoveryEffect>,
}

impl Case {
    async fn new() -> Self {
        let w = World::new().await;
        let blobs = Arc::new(Faulty::default());
        let first = blobs.put(key(1), payload("revision one")).await.unwrap();
        let second = blobs.put(key(2), payload("revision two")).await.unwrap();
        let unrelated_bytes = payload("unrelated");
        let unrelated = blobs.put(key(3), unrelated_bytes.clone()).await.unwrap();
        let m = w.register(1, &[first, second]).await;
        w.register(2, &[unrelated]).await;
        let effects = accepted_deletion(w.topic, m, id(0xCA05E));
        Self {
            w,
            blobs,
            m,
            first,
            second,
            unrelated,
            unrelated_bytes,
            effects,
        }
    }

    async fn replayed(self) -> Self {
        let report = replay(self.w.replay_ports(), &self.effects).await.unwrap();
        assert_eq!(report.applied, 1);
        self
    }

    async fn assert_text_state(&self, m_present: bool) {
        for text in text_refs(1, 2) {
            assert_eq!(self.w.text(text).await.is_some(), m_present);
        }
        for text in text_refs(2, 1) {
            assert!(
                self.w.text(text).await.is_some(),
                "an unrelated material's text is kept"
            );
        }
    }

    async fn blob_present(&self, blob: &BlobRef) -> bool {
        self.blobs.inner.get(blob).await.is_ok()
    }
}

#[tokio::test]
async fn both_revisions_blobs_and_all_text_are_removed_and_an_unrelated_file_is_kept() {
    let case = Case::new().await.replayed().await;
    let erasure = case
        .w
        .erasure(case.w.store.as_ref(), Some(case.blobs.as_ref()));
    assert_eq!(count_unerased(erasure, &case.effects).await.unwrap(), 1);
    case.assert_text_state(true).await;

    let erased = erase_restored(erasure, &case.effects).await.unwrap();

    assert_eq!(erased.len(), 1);
    assert!(erased[0].confirmed());
    assert!(erased[0].texts_removed && erased[0].blobs_removed);
    assert_eq!(erased[0].cause_event_id, id(0xCA05E));
    assert_eq!(erased[0].material_id, case.m);
    assert_eq!(erased[0].trace, TraceStatus::Complete);
    assert!(!case.blob_present(&case.first).await);
    assert!(!case.blob_present(&case.second).await);
    assert_eq!(
        case.blobs.inner.get(&case.unrelated).await.unwrap(),
        case.unrelated_bytes,
        "an unrelated material's attachment is not touched"
    );
    case.assert_text_state(false).await;
    assert_eq!(count_unerased(erasure, &case.effects).await.unwrap(), 0);
    assert_eq!(
        count_pending(case.w.replay_ports(), &case.effects).await,
        Ok(0)
    );

    // A second pass reaches the same state and writes no event.
    let events = case.w.total_events();
    assert_eq!(
        erase_restored(erasure, &case.effects).await.unwrap(),
        erased
    );
    assert_eq!(case.w.total_events(), events);
}

#[tokio::test]
async fn a_copy_without_a_blob_store_or_with_a_failing_one_is_not_confirmed_until_a_retry() {
    let case = Case::new().await.replayed().await;
    let text = case.w.store.as_ref();

    // No blob store: the text is removed, the bytes cannot be confirmed.
    let none = case.w.erasure(text, None);
    let erased = erase_restored(none, &case.effects).await.unwrap();
    assert!(erased[0].texts_removed && !erased[0].blobs_removed);
    assert!(!erased[0].confirmed());
    assert!(case.blob_present(&case.first).await);
    assert_eq!(count_unerased(none, &case.effects).await.unwrap(), 1);

    let erasure = case.w.erasure(text, Some(case.blobs.as_ref()));

    // A failing delete leaves the request unconfirmed; the other key is still tried.
    case.blobs.fail_delete.store(true, Ordering::SeqCst);
    let erased = erase_restored(erasure, &case.effects).await.unwrap();
    assert!(!erased[0].confirmed());
    assert!(case.blob_present(&case.first).await && case.blob_present(&case.second).await);
    assert_eq!(count_unerased(erasure, &case.effects).await.unwrap(), 1);

    // Keys gone but the retention settings unreadable: not confirmed either,
    // by the pass and by reading alone.
    case.blobs.heal();
    case.blobs
        .retention_unreadable
        .store(true, Ordering::SeqCst);
    let erased = erase_restored(erasure, &case.effects).await.unwrap();
    assert!(!erased[0].confirmed());
    assert!(!case.blob_present(&case.first).await && !case.blob_present(&case.second).await);
    assert_eq!(count_unerased(erasure, &case.effects).await.unwrap(), 1);

    // A read that is not "missing" is not a confirmation.
    case.blobs.heal();
    assert_eq!(count_unerased(erasure, &case.effects).await.unwrap(), 0);
    case.blobs.fail_get.store(true, Ordering::SeqCst);
    assert_eq!(count_unerased(erasure, &case.effects).await.unwrap(), 1);

    // The retry reaches the same final state.
    case.blobs.heal();
    let erased = erase_restored(erasure, &case.effects).await.unwrap();
    assert!(erased[0].confirmed());
    assert_eq!(count_unerased(erasure, &case.effects).await.unwrap(), 0);
    case.assert_text_state(false).await;
    assert_eq!(
        case.blobs.inner.get(&case.unrelated).await.unwrap(),
        case.unrelated_bytes
    );
}

#[tokio::test]
async fn a_failing_text_store_leaves_the_request_unconfirmed_and_a_retry_completes() {
    let case = Case::new().await.replayed().await;
    let text = FlakyText {
        inner: case.w.store.clone(),
        fail_erase: AtomicBool::new(true),
    };
    let erasure = case.w.erasure(&text, Some(case.blobs.as_ref()));

    let erased = erase_restored(erasure, &case.effects).await.unwrap();
    assert!(!erased[0].texts_removed && erased[0].blobs_removed);
    assert!(!erased[0].confirmed());
    case.assert_text_state(true).await;
    assert_eq!(count_unerased(erasure, &case.effects).await.unwrap(), 1);

    text.fail_erase.store(false, Ordering::SeqCst);
    let erased = erase_restored(erasure, &case.effects).await.unwrap();
    assert!(erased[0].confirmed());
    case.assert_text_state(false).await;
    assert_eq!(count_unerased(erasure, &case.effects).await.unwrap(), 0);
}

/// `restore_apply` refused: the error names `message`, and the unerased
/// request is still pending.
async fn assert_refused(case: &Case, erasure: RestoredErasurePorts<'_>, message: &str) {
    let error = restore_apply(case.w.replay_ports(), erasure, &case.effects)
        .await
        .unwrap_err();
    assert!(
        matches!(&error, ReplayError::Inconsistent(text) if text.starts_with(message)),
        "{error:?}"
    );
    assert_eq!(
        pending_total(case.w.replay_ports(), erasure, &case.effects).await,
        Ok(1)
    );
}

/// `restore_apply` completes with the one request erased; a second call
/// applies nothing and writes no event; nothing is pending.
async fn assert_completed(case: &Case, erasure: RestoredErasurePorts<'_>) {
    let applied = restore_apply(case.w.replay_ports(), erasure, &case.effects)
        .await
        .unwrap();
    assert_eq!(applied.erased, 1);
    let events = case.w.total_events();
    let again = restore_apply(case.w.replay_ports(), erasure, &case.effects)
        .await
        .unwrap();
    assert_eq!((again.report.applied, again.erased), (0, 1));
    assert_eq!(case.w.total_events(), events);
    assert_eq!(
        pending_total(case.w.replay_ports(), erasure, &case.effects).await,
        Ok(0)
    );
}

const UNCONFIRMED: &str = "1 deletion request(s) are not confirmed removed in the restored stores";
const STILL_PENDING: &str = "1 effect(s) are still pending after the replay";

#[tokio::test]
async fn restore_apply_refuses_a_copy_without_a_blob_store_until_one_is_given() {
    let case = Case::new().await;
    let text = case.w.store.as_ref();
    assert_refused(&case, case.w.erasure(text, None), UNCONFIRMED).await;
    assert_completed(&case, case.w.erasure(text, Some(case.blobs.as_ref()))).await;
    assert!(!case.blob_present(&case.first).await && !case.blob_present(&case.second).await);
}

#[tokio::test]
async fn restore_apply_refuses_a_failing_blob_delete_until_it_is_healed() {
    let case = Case::new().await;
    let erasure = case
        .w
        .erasure(case.w.store.as_ref(), Some(case.blobs.as_ref()));
    case.blobs.fail_delete.store(true, Ordering::SeqCst);
    assert_refused(&case, erasure, UNCONFIRMED).await;
    case.blobs.heal();
    assert_completed(&case, erasure).await;
}

#[tokio::test]
async fn restore_apply_refuses_unreadable_retention_settings_until_they_are_readable() {
    let case = Case::new().await;
    let erasure = case
        .w
        .erasure(case.w.store.as_ref(), Some(case.blobs.as_ref()));
    case.blobs
        .retention_unreadable
        .store(true, Ordering::SeqCst);
    assert_refused(&case, erasure, UNCONFIRMED).await;
    case.blobs.heal();
    assert_completed(&case, erasure).await;
}

#[tokio::test]
async fn a_key_with_a_version_or_an_unreadable_history_is_not_confirmed_by_the_pass_or_by_reading()
{
    let case = Case::new().await.replayed().await;
    let erasure = case
        .w
        .erasure(case.w.store.as_ref(), Some(case.blobs.as_ref()));

    // A version is listed under the keys: they read as missing, the request
    // is still not confirmed, by the pass and by reading alone.
    case.blobs.key_retained.store(true, Ordering::SeqCst);
    let erased = erase_restored(erasure, &case.effects).await.unwrap();
    assert!(erased[0].texts_removed && !erased[0].blobs_removed);
    assert!(!erased[0].confirmed());
    assert!(!case.blob_present(&case.first).await && !case.blob_present(&case.second).await);
    assert_eq!(count_unerased(erasure, &case.effects).await.unwrap(), 1);

    // A history that cannot be read to the end proves nothing either.
    case.blobs.heal();
    case.blobs
        .key_history_unreadable
        .store(true, Ordering::SeqCst);
    let erased = erase_restored(erasure, &case.effects).await.unwrap();
    assert!(!erased[0].confirmed());
    assert_eq!(count_unerased(erasure, &case.effects).await.unwrap(), 1);

    // Healed, the same request is confirmed by reading alone and by the pass.
    case.blobs.heal();
    assert_eq!(count_unerased(erasure, &case.effects).await.unwrap(), 0);
    let erased = erase_restored(erasure, &case.effects).await.unwrap();
    assert!(erased[0].confirmed());
}

#[tokio::test]
async fn restore_apply_refuses_a_key_with_a_version_until_its_history_is_empty() {
    let case = Case::new().await;
    let erasure = case
        .w
        .erasure(case.w.store.as_ref(), Some(case.blobs.as_ref()));
    case.blobs.key_retained.store(true, Ordering::SeqCst);
    assert_refused(&case, erasure, UNCONFIRMED).await;
    case.blobs.heal();
    assert_completed(&case, erasure).await;
}

#[tokio::test]
async fn restore_apply_refuses_an_unreadable_key_history_until_it_is_readable() {
    let case = Case::new().await;
    let erasure = case
        .w
        .erasure(case.w.store.as_ref(), Some(case.blobs.as_ref()));
    case.blobs
        .key_history_unreadable
        .store(true, Ordering::SeqCst);
    assert_refused(&case, erasure, UNCONFIRMED).await;
    case.blobs.heal();
    assert_completed(&case, erasure).await;
}

#[tokio::test]
async fn restore_apply_recounts_key_histories_after_the_pass_and_refuses_what_reading_does_not_prove(
) {
    let case = Case::new().await;
    let erasure = case
        .w
        .erasure(case.w.store.as_ref(), Some(case.blobs.as_ref()));
    // The removal pass proves both keys; the read that follows cannot.
    case.blobs
        .key_history_unreadable
        .store(true, Ordering::SeqCst);
    case.blobs.key_proofs_ok.store(2, Ordering::SeqCst);
    assert_refused(&case, erasure, STILL_PENDING).await;
    case.blobs.heal();
    assert_completed(&case, erasure).await;
}

#[tokio::test]
async fn restore_apply_refuses_an_unexpired_or_retained_upload_until_it_ended_and_is_proven_gone() {
    let case = Case::new().await;
    let upload = case
        .blobs
        .put(key(9), payload("late revision"))
        .await
        .unwrap();
    // The upload for M expires at 20 s of the replay clock; the clock is at 9 s.
    case.w
        .store
        .reserve_attachment(&AttachmentReservation {
            key: upload.key,
            principal_id: id(OWNER),
            topic_id: case.w.topic,
            state: ReservationState::Reserved,
            reserved_at_micros: 1,
            expires_at_micros: 20_000_000,
            target_material_id: Some(case.m),
        })
        .await
        .unwrap();
    let erasure = case
        .w
        .erasure(case.w.store.as_ref(), Some(case.blobs.as_ref()));

    // Deleted and absent, but a write under the reservation may still land.
    assert_refused(&case, erasure, UNCONFIRMED).await;
    assert!(!case.blob_present(&upload).await);
    assert_eq!(count_unerased(erasure, &case.effects).await.unwrap(), 1);

    // Expired, yet a version is listed under the upload's key.
    case.w.replay_clock.set_time(20_000);
    case.blobs.key_retained.store(true, Ordering::SeqCst);
    assert_refused(&case, erasure, UNCONFIRMED).await;

    case.blobs.heal();
    assert_completed(&case, erasure).await;
    assert!(!case.blob_present(&upload).await);
    assert_eq!(
        case.blobs.inner.get(&case.unrelated).await.unwrap(),
        case.unrelated_bytes,
        "an unrelated material's attachment is not touched"
    );
}

#[tokio::test]
async fn reservations_that_cannot_be_read_fail_the_trace_instead_of_listing_no_uploads() {
    let case = Case::new().await.replayed().await;
    let blind = BlindUploads {
        inner: case.w.store.clone(),
    };
    let erasure = case.w.erasure(&blind, Some(case.blobs.as_ref()));

    assert!(count_unerased(erasure, &case.effects).await.is_err());
    case.assert_text_state(true).await;
    assert!(erase_restored(erasure, &case.effects).await.is_err());
    assert!(
        case.blob_present(&case.first).await && case.blob_present(&case.second).await,
        "no blob is removed from a request whose uploads cannot be listed"
    );
    case.assert_text_state(false).await;
}

#[tokio::test]
async fn restore_apply_refuses_a_failing_text_store_until_it_is_healed() {
    let case = Case::new().await;
    let text = FlakyText {
        inner: case.w.store.clone(),
        fail_erase: AtomicBool::new(true),
    };
    let erasure = case.w.erasure(&text, Some(case.blobs.as_ref()));
    assert_refused(&case, erasure, UNCONFIRMED).await;
    text.fail_erase.store(false, Ordering::SeqCst);
    assert_completed(&case, erasure).await;
}

#[tokio::test]
async fn restore_apply_recounts_after_the_pass_and_refuses_what_reading_does_not_confirm() {
    let case = Case::new().await;
    let erasure = case
        .w
        .erasure(case.w.store.as_ref(), Some(case.blobs.as_ref()));
    // The removal pass confirms (its retention check passes once); the read
    // that follows cannot confirm the retention settings.
    case.blobs
        .retention_unreadable
        .store(true, Ordering::SeqCst);
    case.blobs.retention_ok_once.store(true, Ordering::SeqCst);
    assert_refused(&case, erasure, STILL_PENDING).await;
    case.blobs.heal();
    assert_completed(&case, erasure).await;
}

#[tokio::test]
async fn restore_apply_accepts_a_record_without_deletions_and_a_text_only_deletion() {
    let w = World::new().await;
    let none = w.erasure(w.store.as_ref(), None);
    let applied = restore_apply(w.replay_ports(), none, &[]).await.unwrap();
    assert_eq!(
        (applied.report, applied.erased),
        (ReplayReport::default(), 0)
    );
    assert_eq!(pending_total(w.replay_ports(), none, &[]).await, Ok(0));

    let material = w.register(1, &[]).await;
    let effects = accepted_deletion(w.topic, material, id(0xCA05E));
    assert_eq!(pending_total(w.replay_ports(), none, &effects).await, Ok(1));
    let applied = restore_apply(w.replay_ports(), none, &effects)
        .await
        .unwrap();
    assert_eq!((applied.report.applied, applied.erased), (1, 1));
    for text in text_refs(1, 1) {
        assert_eq!(w.text(text).await, None);
    }
    assert_eq!(pending_total(w.replay_ports(), none, &effects).await, Ok(0));
}

#[tokio::test]
async fn a_request_the_backup_already_holds_is_original_and_nothing_is_written() {
    let w = World::new().await;
    let material = w.register(1, &[]).await;
    let cause = id(0xCA05E);
    w.request(material, cause).await;
    let effects = vec![deletion_effect(w.topic, material, cause)];
    let events = w.total_events();

    assert_eq!(
        replay(w.replay_ports(), &effects).await,
        Ok(ReplayReport {
            applied: 0,
            skipped: 1,
            noop: 0
        })
    );
    assert_eq!(w.total_events(), events);
    let confirmed = confirm_deletions(w.replay_ports(), &effects).await.unwrap();
    assert_eq!(confirmed.len(), 1);
    assert_eq!(confirmed[0].reflected, Reflected::Original);
    assert!(confirmed[0].reflected.is_durable());
    assert_eq!(confirmed[0].request_event_id, Some(cause));
    assert_eq!(confirmed[0].stream_version, Some(2));

    // The ledger holds the request: whatever the record says about its commit
    // (even a refusal that contradicts the ledger) changes nothing.
    let with_refusal = vec![
        effects[0].clone(),
        RecoveryEffect::rejected_for(&effects[0]),
    ];
    assert_eq!(
        replay(w.replay_ports(), &with_refusal).await,
        Ok(ReplayReport {
            applied: 0,
            skipped: 1,
            noop: 0
        })
    );
    assert_eq!(w.total_events(), events);
    let confirmed = confirm_deletions(w.replay_ports(), &with_refusal)
        .await
        .unwrap();
    assert_eq!(confirmed[0].reflected, Reflected::Original);

    // The backup holds the request but the bytes came back with the dump.
    let erasure = w.erasure(w.store.as_ref(), None);
    assert_eq!(count_unerased(erasure, &effects).await.unwrap(), 1);
    let erased = erase_restored(erasure, &effects).await.unwrap();
    assert!(erased[0].confirmed());
    assert_eq!(erased[0].request_event_id, cause);
    for text in text_refs(1, 1) {
        assert_eq!(w.text(text).await, None);
    }
}

#[tokio::test]
async fn an_absent_material_creates_nothing_and_another_request_restricts_without_a_new_event() {
    let w = World::new().await;
    let absent = deletion_effect(w.topic, id(0xDEAD_0001), id(0xCA05E));
    let events = w.total_events();
    assert_eq!(
        replay(w.replay_ports(), std::slice::from_ref(&absent)).await,
        Ok(ReplayReport {
            applied: 0,
            skipped: 0,
            noop: 1
        })
    );
    assert_eq!(w.total_events(), events);
    let confirmed = confirm_deletions(w.replay_ports(), std::slice::from_ref(&absent))
        .await
        .unwrap();
    assert_eq!(confirmed[0].reflected, Reflected::TargetAbsent);
    assert!(confirmed[0].reflected.is_durable());
    assert_eq!(confirmed[0].request_event_id, None);
    assert_eq!(confirmed[0].stream_version, None);
    let erasure = w.erasure(w.store.as_ref(), None);
    assert_eq!(
        erase_restored(erasure, std::slice::from_ref(&absent))
            .await
            .unwrap(),
        Vec::new()
    );
    assert_eq!(
        count_pending(w.replay_ports(), std::slice::from_ref(&absent)).await,
        Ok(0)
    );
    assert_eq!(
        count_unerased(erasure, std::slice::from_ref(&absent)).await,
        Ok(0)
    );

    // Another cause already restricts the material.
    let material = w.register(1, &[]).await;
    let other = id(0xBEEF);
    w.request(material, other).await;
    let events = w.total_events();
    let effects = vec![deletion_effect(w.topic, material, id(0xC0DE))];
    assert_eq!(
        replay(w.replay_ports(), &effects).await,
        Ok(ReplayReport {
            applied: 0,
            skipped: 0,
            noop: 1
        })
    );
    assert_eq!(w.total_events(), events);
    let confirmed = confirm_deletions(w.replay_ports(), &effects).await.unwrap();
    assert_eq!(confirmed[0].reflected, Reflected::ByOtherRequest);
    assert_eq!(confirmed[0].request_event_id, Some(other));
    assert_eq!(confirmed[0].stream_version, Some(2));
    let erased = erase_restored(erasure, &effects).await.unwrap();
    assert_eq!(erased.len(), 1);
    assert_eq!(erased[0].request_event_id, other);
    assert!(erased[0].confirmed());
}

#[tokio::test]
async fn a_mixed_record_judges_every_effect_on_its_own_in_record_order() {
    let w = World::new().await;
    let material = w.register(1, &[]).await;
    let mut effects = vec![withdrawal_effect(w.topic, material, id(0xC001))];
    effects.extend(accepted_deletion(w.topic, material, id(0xC002)));
    effects.push(stop_effect(w.topic, id(0x5A5A), id(0xC003)));
    effects.push(deletion_effect(w.topic, id(0xDEAD_0001), id(0xC004)));

    assert_eq!(count_pending(w.replay_ports(), &effects).await, Ok(2));
    assert_eq!(
        replay(w.replay_ports(), &effects).await,
        Ok(ReplayReport {
            applied: 2,
            skipped: 0,
            noop: 2
        })
    );
    let kinds: Vec<&str> = w
        .events_of(material)
        .iter()
        .map(|recorded| match &recorded.event {
            DomainEvent::MaterialRegistered(_) => "registered",
            DomainEvent::MaterialWithdrawn(_) => "withdrawn",
            DomainEvent::MaterialDeletionRequested(_) => "deletion",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["registered", "withdrawn", "deletion"]);

    let events = w.total_events();
    assert_eq!(
        replay(w.replay_ports(), &effects).await,
        Ok(ReplayReport {
            applied: 0,
            skipped: 2,
            noop: 2
        })
    );
    assert_eq!(w.total_events(), events);
    assert_eq!(count_pending(w.replay_ports(), &effects).await, Ok(0));
}

#[tokio::test]
async fn an_accepted_request_the_backup_lacks_is_applied_for_the_person_the_record_names() {
    let w = World::new().await;
    let material = w.register(1, &[]).await;
    // The record holds the intent and the receipt of its commit; the backup
    // was taken before the request.
    let effects = accepted_deletion(w.topic, material, id(0xCA05E));

    assert_eq!(count_pending(w.replay_ports(), &effects).await, Ok(1));
    assert_eq!(count_unproven(w.replay_ports(), &effects).await, Ok(0));
    assert_eq!(
        replay(w.replay_ports(), &effects).await,
        Ok(ReplayReport {
            applied: 1,
            skipped: 0,
            noop: 0
        })
    );
    let stream = w.events_of(material);
    let request = stream.last().unwrap();
    assert_eq!(request.header.causation_id, id(0xCA05E));
    assert_eq!(request.header.actor.kind, ActorKind::System);
    match &request.event {
        DomainEvent::MaterialDeletionRequested(event) => {
            assert_eq!(event.requested_by, id(OWNER));
            assert_eq!(event.material_id, material);
            assert_eq!(event.material_version, 1);
        }
        other => panic!("expected the request, found {other:?}"),
    }
    assert_eq!(count_pending(w.replay_ports(), &effects).await, Ok(0));
}

#[tokio::test]
async fn an_unproven_request_stops_the_restore_before_anything_is_written_or_erased() {
    let case = Case::new().await;
    // The record holds the intent only: nothing says its commit happened (a
    // failed commit, or a server function cancelled before it returned).
    let effects = vec![deletion_effect(case.w.topic, case.m, id(0xCA05E))];
    let erasure = case
        .w
        .erasure(case.w.store.as_ref(), Some(case.blobs.as_ref()));
    let events = case.w.total_events();

    let confirmed = confirm_deletions(case.w.replay_ports(), &effects)
        .await
        .unwrap();
    assert_eq!(confirmed[0].reflected, Reflected::Unproven);
    assert!(!confirmed[0].reflected.is_durable());
    assert_eq!(confirmed[0].request_event_id, None);
    assert_eq!(count_unproven(case.w.replay_ports(), &effects).await, Ok(1));
    assert_eq!(count_pending(case.w.replay_ports(), &effects).await, Ok(1));
    assert_eq!(
        pending_total(case.w.replay_ports(), erasure, &effects).await,
        Ok(1)
    );

    assert_eq!(
        replay(case.w.replay_ports(), &effects).await,
        Err(ReplayError::Unproven(1))
    );
    assert_eq!(
        restore_apply(case.w.replay_ports(), erasure, &effects).await,
        Err(ReplayError::Unproven(1))
    );
    assert_eq!(
        erase_restored(erasure, &effects).await,
        Err(ReplayError::Unproven(1))
    );
    assert_eq!(count_unerased(erasure, &effects).await, Ok(0));
    assert_eq!(case.w.total_events(), events, "no request was written");
    case.assert_text_state(true).await;
    assert!(case.blob_present(&case.first).await && case.blob_present(&case.second).await);
}

#[tokio::test]
async fn one_unproven_request_among_proven_ones_stops_the_whole_replay_before_any_write() {
    let w = World::new().await;
    let proven = w.register(1, &[]).await;
    let unproven = w.register(2, &[]).await;
    let mut effects = accepted_deletion(w.topic, proven, id(0xC001));
    effects.push(deletion_effect(w.topic, unproven, id(0xC002)));
    let events = w.total_events();
    let none = w.erasure(w.store.as_ref(), None);

    assert_eq!(count_unproven(w.replay_ports(), &effects).await, Ok(1));
    assert_eq!(count_pending(w.replay_ports(), &effects).await, Ok(2));
    assert_eq!(
        replay(w.replay_ports(), &effects).await,
        Err(ReplayError::Unproven(1))
    );
    assert_eq!(
        restore_apply(w.replay_ports(), none, &effects).await,
        Err(ReplayError::Unproven(1))
    );
    assert_eq!(w.total_events(), events, "the proven request waited too");
    for number in [1, 2] {
        for text in text_refs(number, 1) {
            assert!(w.text(text).await.is_some(), "material {number}");
        }
    }
}

#[tokio::test]
async fn a_receipt_proves_only_the_request_it_names() {
    let w = World::new().await;
    let material = w.register(1, &[]).await;
    let asked = deletion_effect(w.topic, material, id(0xC001));
    let other = deletion_effect(w.topic, material, id(0xC002));
    let effects = vec![asked, RecoveryEffect::accepted_for(&other)];
    assert_eq!(count_unproven(w.replay_ports(), &effects).await, Ok(1));
    assert_eq!(
        replay(w.replay_ports(), &effects).await,
        Err(ReplayError::Unproven(1))
    );
}

#[tokio::test]
async fn a_request_retried_into_the_record_twice_is_counted_once() {
    let w = World::new().await;
    let material = w.register(1, &[]).await;
    let effect = deletion_effect(w.topic, material, id(0xC001));
    let effects = vec![effect.clone(), effect];
    assert_eq!(count_unproven(w.replay_ports(), &effects).await, Ok(1));
    assert_eq!(
        replay(w.replay_ports(), &effects).await,
        Err(ReplayError::Unproven(1))
    );
}

#[tokio::test]
async fn a_refused_request_is_a_noop_that_leaves_the_text_readable() {
    let w = World::new().await;
    let material = w.register(1, &[]).await;
    let intent = deletion_effect(w.topic, material, id(0xCA05E));
    let effects = vec![intent.clone(), RecoveryEffect::rejected_for(&intent)];
    let none = w.erasure(w.store.as_ref(), None);
    let events = w.total_events();

    assert_eq!(count_pending(w.replay_ports(), &effects).await, Ok(0));
    assert_eq!(count_unproven(w.replay_ports(), &effects).await, Ok(0));
    let confirmed = confirm_deletions(w.replay_ports(), &effects).await.unwrap();
    assert_eq!(confirmed[0].reflected, Reflected::Unaccepted);
    assert!(confirmed[0].reflected.is_durable());
    assert_eq!(confirmed[0].request_event_id, None);

    let applied = restore_apply(w.replay_ports(), none, &effects)
        .await
        .unwrap();
    assert_eq!(
        (
            applied.report.applied,
            applied.report.skipped,
            applied.report.noop,
            applied.erased
        ),
        (0, 0, 1, 0)
    );
    assert_eq!(w.total_events(), events, "no request event was created");
    for text in text_refs(1, 1) {
        assert!(w.text(text).await.is_some(), "the text stays readable");
    }
    assert_eq!(pending_total(w.replay_ports(), none, &effects).await, Ok(0));
}

#[tokio::test]
async fn an_acceptance_wins_over_a_refusal_of_the_same_request_in_either_order() {
    for refusal_first in [true, false] {
        let w = World::new().await;
        let material = w.register(1, &[]).await;
        let intent = deletion_effect(w.topic, material, id(0xCA05E));
        let refused = RecoveryEffect::rejected_for(&intent);
        let accepted = RecoveryEffect::accepted_for(&intent);
        let effects = if refusal_first {
            vec![intent, refused, accepted]
        } else {
            vec![intent, accepted, refused]
        };
        assert_eq!(
            replay(w.replay_ports(), &effects).await,
            Ok(ReplayReport {
                applied: 1,
                skipped: 0,
                noop: 0
            }),
            "refusal first: {refusal_first}"
        );
        assert_eq!(count_pending(w.replay_ports(), &effects).await, Ok(0));
    }
}

/// A live record store that holds each batch of `batches` in its own segment.
async fn record_with(batches: &[Vec<RecoveryEffect>]) -> MemoryRecoveryRecord {
    let record = MemoryRecoveryRecord::default();
    record.init(id(0x5001)).await.unwrap();
    for batch in batches {
        record.append(batch).await.unwrap();
    }
    record
}

#[tokio::test]
async fn recovery_evidence_another_requests_refusal_does_not_delete_until_this_one_is_accepted() {
    // A was refused, B was accepted, both for one material; the backup was
    // taken before either.
    let w = World::new().await;
    let material = w.register(1, &[]).await;
    let refused = deletion_effect(w.topic, material, id(0xA11));
    let intent = deletion_effect(w.topic, material, id(0xB22));
    let none = w.erasure(w.store.as_ref(), None);
    let events = w.total_events();

    // The record ends after A's refusal.
    let prefix = vec![refused.clone(), RecoveryEffect::rejected_for(&refused)];
    let applied = restore_apply(w.replay_ports(), none, &prefix)
        .await
        .unwrap();
    assert_eq!(
        (applied.report.applied, applied.report.noop, applied.erased),
        (0, 1, 0)
    );
    assert_eq!(w.total_events(), events, "no request event was created");
    for text in text_refs(1, 1) {
        assert!(w.text(text).await.is_some(), "the text stays readable");
    }

    // B's intent without its acceptance is unproven, not applied.
    let mut with_intent = prefix.clone();
    with_intent.push(intent.clone());
    assert_eq!(
        replay(w.replay_ports(), &with_intent).await,
        Err(ReplayError::Unproven(1))
    );
    for text in text_refs(1, 1) {
        assert!(w.text(text).await.is_some(), "the text stays readable");
    }

    // Once B's acceptance is in the record, the same record erases.
    let mut full = with_intent;
    full.push(RecoveryEffect::accepted_for(&intent));
    let applied = restore_apply(w.replay_ports(), none, &full).await.unwrap();
    assert_eq!(applied.report.applied, 1);
    for text in text_refs(1, 1) {
        assert!(w.text(text).await.is_none(), "the text is erased");
    }
}

#[tokio::test]
async fn recovery_evidence_a_lost_outcome_is_settled_by_resolve_before_an_older_backup_restores() {
    // The live database holds B's request; the commit landed and its outcome
    // task was lost, so the record holds the intent only. The older backup
    // (a second database) was taken before the request.
    let live = World::new().await;
    let backup = World::new().await;
    let material = live.register(1, &[]).await;
    assert_eq!(backup.register(1, &[]).await, material);
    assert_eq!(live.topic, backup.topic);
    let cause = id(0xCA05E);
    live.request(material, cause).await;
    let record = record_with(&[vec![deletion_effect(live.topic, material, cause)]]).await;
    let effects = gate(&record, None).await.unwrap().effects();
    let none = backup.erasure(backup.store.as_ref(), None);

    // The live ports see nothing unproven: the request is in the ledger.
    assert_eq!(count_unproven(live.replay_ports(), &effects).await, Ok(0));
    // The older backup refuses to restore from this record.
    assert_eq!(count_unproven(backup.replay_ports(), &effects).await, Ok(1));
    assert_eq!(
        replay(backup.replay_ports(), &effects).await,
        Err(ReplayError::Unproven(1))
    );

    // `recovery-resolve` without --writers-stopped writes the acceptance.
    let resolution = resolve_unproven(&record, live.store.as_ref(), &effects, false)
        .await
        .unwrap();
    assert_eq!(
        resolution,
        Resolution {
            accepted: 1,
            rejected: 0,
            unresolved: 0
        }
    );

    // The same record now erases on the older backup.
    let effects = gate(&record, None).await.unwrap().effects();
    assert_eq!(count_unproven(backup.replay_ports(), &effects).await, Ok(0));
    let applied = restore_apply(backup.replay_ports(), none, &effects)
        .await
        .unwrap();
    assert_eq!(applied.report.applied, 1);
    for text in text_refs(1, 1) {
        assert!(backup.text(text).await.is_none(), "the text is erased");
    }
}

#[tokio::test]
async fn recovery_evidence_a_request_absent_from_the_ledger_stays_unproven_without_writers_stopped()
{
    // The live ledger holds the material but not the request.
    let live = World::new().await;
    let backup = World::new().await;
    let material = live.register(1, &[]).await;
    backup.register(1, &[]).await;
    let record = record_with(&[vec![deletion_effect(live.topic, material, id(0xCA05E))]]).await;
    let effects = gate(&record, None).await.unwrap().effects();
    let segments = record.segments().len();

    let resolution = resolve_unproven(&record, live.store.as_ref(), &effects, false)
        .await
        .unwrap();
    assert_eq!(
        resolution,
        Resolution {
            accepted: 0,
            rejected: 0,
            unresolved: 1
        }
    );
    assert_eq!(record.segments().len(), segments, "nothing was recorded");
    let effects = gate(&record, None).await.unwrap().effects();
    assert_eq!(count_unproven(backup.replay_ports(), &effects).await, Ok(1));
    assert_eq!(
        replay(backup.replay_ports(), &effects).await,
        Err(ReplayError::Unproven(1))
    );
    for text in text_refs(1, 1) {
        assert!(backup.text(text).await.is_some(), "the text stays readable");
    }
}

#[tokio::test]
async fn an_effect_without_an_actor_is_inconsistent_not_ignored() {
    let w = World::new().await;
    let material = w.register(1, &[]).await;
    let no_actor = RecoveryEffect {
        actor_id: None,
        ..deletion_effect(w.topic, material, id(0xCA05E))
    };
    assert!(matches!(
        replay(w.replay_ports(), &[no_actor]).await,
        Err(ReplayError::Inconsistent(_))
    ));
}

/// A recovery record with an installation genesis, one withdrawal, one
/// deletion, the receipt of its accepted commit, then one share stop: the
/// deletion is in sequence 2 and its receipt in sequence 3 of 4.
struct Recorded {
    record: MemoryRecoveryRecord,
    effects: Vec<RecoveryEffect>,
}

async fn record_of(w: &World, material: Uuid) -> Recorded {
    let record = MemoryRecoveryRecord::default();
    record.init(id(0x87)).await.unwrap();
    let deletion = deletion_effect(w.topic, material, id(0xCA05E));
    let effects = vec![
        withdrawal_effect(w.topic, id(0xDEAD_0002), id(0xC001)),
        deletion.clone(),
        RecoveryEffect::accepted_for(&deletion),
        stop_effect(w.topic, id(0x5A5A), id(0xC003)),
    ];
    for effect in &effects {
        record.append(std::slice::from_ref(effect)).await.unwrap();
    }
    Recorded { record, effects }
}

fn exit_of(result: Result<VerifiedRecord, GateError>) -> i32 {
    result.unwrap_err().exit_code()
}

/// The order `recovery-apply` follows: the gate first, and only a record that
/// passes it is replayed.
async fn open_like_apply(
    w: &World,
    segments: Vec<Segment>,
    expected: &RecordHead,
    effects: &[RecoveryEffect],
) -> Result<ReplayReport, i32> {
    let verified = verify_segments(segments, Some(expected)).map_err(|error| error.exit_code())?;
    assert!(!verified.effects().is_empty());
    Ok(replay(w.replay_ports(), effects).await.unwrap())
}

#[tokio::test]
async fn the_deletion_head_as_expected_head_admits_only_a_record_that_reaches_the_effect() {
    let w = World::new().await;
    let material = w.register(1, &[]).await;
    let Recorded { record, effects } = record_of(&w, material).await;
    let segments = record.segments();
    assert_eq!(segments.len(), 5);
    let verified = verify_segments(segments.clone(), None).unwrap();
    let head = verified
        .deletion_head()
        .expect("the record holds a deletion");
    assert_eq!(
        head,
        segments[3].head(),
        "the head reaches the receipt, not only the effect"
    );
    assert_eq!(head.sequence, 3);
    assert_ne!(head, verified.head, "a later segment follows the deletion");

    // The intact record passes the gate, then the replay applies the request.
    assert!(gate(&record, Some(&head)).await.is_ok());
    let events = w.total_events();
    assert_eq!(
        open_like_apply(&w, segments.clone(), &head, &effects).await,
        Ok(ReplayReport {
            applied: 1,
            skipped: 0,
            noop: 2
        })
    );
    assert_eq!(w.total_events(), events + 1);

    // Every failing record is stopped before any replay or removal starts.
    let fresh = World::new().await;
    let fresh_material = fresh.register(1, &[]).await;
    let fresh_effects = [deletion_effect(fresh.topic, fresh_material, id(0xCA05E))];
    let before = fresh.total_events();

    // The export was interrupted right after the commit: the deletion segment is missing.
    let interrupted = segments[..2].to_vec();
    assert_eq!(
        open_like_apply(&fresh, interrupted.clone(), &head, &fresh_effects).await,
        Err(14)
    );
    assert_eq!(exit_of(verify_segments(interrupted, Some(&head))), 14);

    // The export holds the effect but lost the receipt of its commit.
    let without_receipt = segments[..3].to_vec();
    assert_eq!(
        open_like_apply(&fresh, without_receipt.clone(), &head, &fresh_effects).await,
        Err(14)
    );
    assert_eq!(exit_of(verify_segments(without_receipt, Some(&head))), 14);

    // A middle segment is missing.
    let mut gap = segments.clone();
    gap.remove(1);
    assert_eq!(
        open_like_apply(&fresh, gap, &head, &fresh_effects).await,
        Err(13)
    );

    // A segment was altered after it was sealed.
    let mut corrupt = segments.clone();
    corrupt[2].effects[0].recorded_at += 1;
    assert_eq!(
        open_like_apply(&fresh, corrupt, &head, &fresh_effects).await,
        Err(12)
    );

    // An older export: complete and valid, but taken before the deletion.
    for older in [1, 2, 3] {
        assert_eq!(
            open_like_apply(&fresh, segments[..older].to_vec(), &head, &fresh_effects).await,
            Err(14)
        );
    }
    assert_eq!(fresh.total_events(), before, "nothing was replayed");
}

#[tokio::test]
async fn a_record_without_a_deletion_has_no_deletion_head() {
    let w = World::new().await;
    let record = MemoryRecoveryRecord::default();
    record.init(id(0x87)).await.unwrap();
    record
        .append(&[stop_effect(w.topic, id(0x5A5A), id(0xC003))])
        .await
        .unwrap();
    let verified = gate(&record, None).await.unwrap();
    assert!(verified.deletion_positions().is_empty());
    assert_eq!(verified.deletion_head(), None);
}

#[tokio::test]
async fn positions_name_the_segment_of_every_deletion_and_the_ledger_reflection() {
    let w = World::new().await;
    let first = w.register(1, &[]).await;
    let second = w.register(2, &[]).await;
    let record = MemoryRecoveryRecord::default();
    record.init(id(0x87)).await.unwrap();
    let mut effects = accepted_deletion(w.topic, first, id(0xC001));
    effects.push(stop_effect(w.topic, id(0x5A5A), id(0xC002)));
    effects.extend(accepted_deletion(w.topic, second, id(0xC003)));
    for effect in &effects {
        record.append(std::slice::from_ref(effect)).await.unwrap();
    }
    // genesis, effect 1, receipt 1, stop, effect 2, receipt 2
    let segments = record.segments();
    let verified = gate(&record, None).await.unwrap();

    let positions = verified.deletion_positions();
    assert_eq!(positions.len(), 2);
    assert_eq!(
        (positions[0].cause_event_id, positions[0].material_id),
        (id(0xC001), first)
    );
    assert_eq!(
        (positions[1].cause_event_id, positions[1].material_id),
        (id(0xC003), second)
    );
    assert_eq!(positions[0].topic_id, w.topic);
    assert_eq!(positions[0].head(), segments[1].head());
    assert_eq!(positions[1].head(), segments[4].head());
    assert_eq!(positions[1].segment_digest, segments[4].digest);
    assert_eq!(verified.deletion_head(), Some(segments[5].head()));

    // Before the replay neither is in the restored ledger; the position is
    // still the record's.
    let missing = confirm_deletions(w.replay_ports(), &effects).await.unwrap();
    assert_eq!(
        missing.iter().map(|c| c.reflected).collect::<Vec<_>>(),
        [Reflected::Missing, Reflected::Missing]
    );
    assert!(missing.iter().all(|c| !c.reflected.is_durable()));
    assert_eq!(count_pending(w.replay_ports(), &effects).await, Ok(2));

    replay(w.replay_ports(), &effects).await.unwrap();
    let replayed = confirm_deletions(w.replay_ports(), &effects).await.unwrap();
    assert_eq!(
        replayed.iter().map(|c| c.reflected).collect::<Vec<_>>(),
        [Reflected::Replayed, Reflected::Replayed]
    );
    assert_eq!(
        replayed
            .iter()
            .map(|c| c.stream_version)
            .collect::<Vec<_>>(),
        [Some(2), Some(2)]
    );
    assert_eq!(
        replayed.iter().map(|c| c.material_id).collect::<Vec<_>>(),
        [first, second]
    );
    let requests: Vec<Uuid> = replayed
        .iter()
        .map(|confirmation| confirmation.request_event_id.unwrap())
        .collect();
    assert_ne!(requests[0], requests[1]);
}
