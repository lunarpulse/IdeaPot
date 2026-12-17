// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The bytes of every revision of a file original: a deletion request lists
//! one blob per revision (each uploaded under its own key), and `erase_blobs`
//! removes each key, reads the store again, and only then, after the store's
//! retention settings were confirmed in the same pass, reports it removed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use ideapot_application::testkit::{
    blob_memory::MemoryBlobStore,
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
    extraction_stub::StubExtractionPort,
    recovery_memory::MemoryRecoveryRecord,
};
use ideapot_application::*;
use ideapot_wire::workbench::*;
use parking_lot::Mutex;

const OWNER: u128 = 1;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn person(who: u128) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id(who).to_string(),
        },
    }
}

fn reference(content: u128) -> ContentRef {
    ContentRef {
        content_id: id(content),
        version: 1,
    }
}

fn key(n: u128) -> BlobKey {
    BlobKey(id(0xB000 + n))
}

fn payload(marker: &str) -> Vec<u8> {
    format!("%PDF-1.4\n% {marker}\n%%EOF\n").into_bytes()
}

fn pdf(blob: BlobRef) -> MaterialAttachment {
    MaterialAttachment {
        channel: InputChannel::Pdf,
        blob,
        media_type: PDF_MEDIA_TYPE.into(),
        extraction: ExtractionState::Extracted,
        extraction_issue: None,
    }
}

/// A blob store that fails, does nothing, or cannot be read on demand, and
/// counts how often the retention settings were asked for.
#[derive(Default)]
struct Faulty {
    inner: MemoryBlobStore,
    fail_delete: Mutex<BTreeSet<BlobKey>>,
    noop_delete: Mutex<BTreeSet<BlobKey>>,
    fail_get: Mutex<BTreeSet<BlobKey>>,
    retention_unreadable: AtomicBool,
    confirmations: AtomicUsize,
    /// Blobs a retention check is asked about; each one still stored when
    /// the check runs is recorded, so the check's place in the pass is pinned.
    watched: Mutex<Vec<BlobRef>>,
    present_at_confirmation: Mutex<Vec<BlobKey>>,
}

impl Faulty {
    fn confirmations(&self) -> usize {
        self.confirmations.load(Ordering::SeqCst)
    }

    /// The watched keys that were still stored at each retention check.
    fn present_at_confirmation(&self) -> Vec<BlobKey> {
        self.present_at_confirmation.lock().clone()
    }

    /// Clears every injected fault.
    fn heal(&self) {
        self.fail_delete.lock().clear();
        self.noop_delete.lock().clear();
        self.fail_get.lock().clear();
        self.retention_unreadable.store(false, Ordering::SeqCst);
    }

    async fn stored(&self, blob: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        self.inner.get(blob).await
    }
}

#[async_trait]
impl BlobStorePort for Faulty {
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        self.inner.put(key, bytes).await
    }

    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        if self.fail_get.lock().contains(&reference.key) {
            return Err(BlobStoreError::Storage("injected read failure".into()));
        }
        self.inner.get(reference).await
    }

    async fn delete(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        if self.fail_delete.lock().contains(key) {
            return Err(BlobStoreError::Storage("injected delete failure".into()));
        }
        if self.noop_delete.lock().contains(key) {
            return Ok(());
        }
        self.inner.delete(key).await
    }
}

#[async_trait]
impl BlobEraserPort for Faulty {
    async fn confirm_unretained(&self) -> Result<(), BlobStoreError> {
        self.confirmations.fetch_add(1, Ordering::SeqCst);
        let watched = self.watched.lock().clone();
        for blob in watched {
            if self.inner.get(&blob).await.is_ok() {
                self.present_at_confirmation.lock().push(blob.key);
            }
        }
        if self.retention_unreadable.load(Ordering::SeqCst) {
            return Err(BlobStoreError::Storage("injected retention failure".into()));
        }
        Ok(())
    }
}

struct World {
    store: Arc<MemoryCommitPort>,
    recorder: Arc<MemoryRecoveryRecord>,
    ids: FakeId,
    clock: FakeClock,
    topic: Uuid,
    fixture: AtomicU64,
}

impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let recorder = Arc::new(MemoryRecoveryRecord::default());
        recorder.init(id(0x5001)).await.unwrap();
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
            recorder,
            ids,
            clock,
            topic,
            fixture: AtomicU64::new(0),
        }
    }

    async fn send(
        &self,
        command: u128,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        let recording = RecordingCommitPort::new(self.store.clone(), self.recorder.clone());
        handle_workbench(
            WorkbenchCommandPorts {
                commit: &recording,
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &person(OWNER),
            WorkbenchCommandWire {
                command_id: id(command),
                topic_id: self.topic,
                action,
            },
        )
        .await
    }

    async fn append(
        &self,
        stream: Uuid,
        version: u64,
        event: DomainEvent,
        writes: Vec<ContentWrite>,
    ) {
        let n = u128::from(self.fixture.fetch_add(1, Ordering::SeqCst));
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
                        event_id: id(0xE000_0000 + n),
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
        self.append(
            material,
            0,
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
            self.append(
                material,
                index as u64,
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

    /// Requests the deletion of `material` and derives its removal list the
    /// way every retry does: from the ledger.
    async fn request(&self, command: u128, material: Uuid) -> Uuid {
        self.send(
            command,
            WorkbenchActionWire::RequestMaterialDeletion {
                material_id: material,
            },
        )
        .await
        .expect("the registrant's request is accepted");
        self.store
            .events()
            .into_iter()
            .find(|recorded| {
                recorded.header.stream_id == material
                    && matches!(recorded.event, DomainEvent::MaterialDeletionRequested(_))
            })
            .unwrap()
            .header
            .event_id
    }

    async fn targets(&self, cause: Uuid) -> RemovalTargets {
        let snapshot = self
            .store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap();
        RemovalTargets::trace(&snapshot, self.store.as_ref(), cause)
            .await
            .unwrap()
            .unwrap()
    }
}

/// Material M with two file revisions under different keys, an unrelated
/// material U with its own file, every blob stored, M's deletion requested.
struct Case {
    w: World,
    blobs: Arc<Faulty>,
    cause: Uuid,
    first: BlobRef,
    second: BlobRef,
    unrelated: BlobRef,
    unrelated_bytes: Vec<u8>,
}

impl Case {
    async fn new() -> Self {
        let w = World::new().await;
        let blobs = Arc::new(Faulty::default());
        let first = blobs.put(key(1), payload("revision one")).await.unwrap();
        let second = blobs.put(key(2), payload("revision two")).await.unwrap();
        blobs.watched.lock().extend([first, second]);
        let unrelated_bytes = payload("unrelated");
        let unrelated = blobs.put(key(3), unrelated_bytes.clone()).await.unwrap();
        let m = w.register(1, &[first, second]).await;
        w.register(2, &[unrelated]).await;
        let cause = w.request(0x7001, m).await;
        Self {
            w,
            blobs,
            cause,
            first,
            second,
            unrelated,
            unrelated_bytes,
        }
    }

    async fn pass(&self) -> BlobErasureReport {
        // A retry derives the list again.
        let targets = self.w.targets(self.cause).await;
        erase_blobs(self.blobs.as_ref(), &targets).await
    }

    async fn assert_unrelated_kept(&self) {
        assert_eq!(
            self.blobs.stored(&self.unrelated).await.unwrap(),
            self.unrelated_bytes,
            "an unrelated material's attachment is not touched"
        );
    }

    async fn assert_missing(&self, blob: &BlobRef) {
        assert_eq!(
            self.blobs.stored(blob).await,
            Err(BlobStoreError::Missing(blob.key))
        );
    }
}

fn states(report: &BlobErasureReport) -> Vec<(BlobRef, BlobState)> {
    report
        .blobs
        .iter()
        .map(|blob| (blob.blob, blob.state))
        .collect()
}

#[tokio::test]
async fn every_revisions_key_is_removed_and_an_unrelated_attachment_is_kept() {
    let case = Case::new().await;
    case.blobs.stored(&case.first).await.unwrap();
    case.blobs.stored(&case.second).await.unwrap();

    let report = case.pass().await;

    assert_eq!(
        states(&report),
        vec![
            (case.first, BlobState::Removed),
            (case.second, BlobState::Removed)
        ]
    );
    assert!(report.blobs_removed());
    assert_eq!(report.unconfirmed().count(), 0);
    assert_eq!(report.cause_event_id, case.cause);
    assert_eq!(
        report
            .blobs
            .iter()
            .map(|blob| blob.material_version)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    case.assert_missing(&case.first).await;
    case.assert_missing(&case.second).await;
    case.assert_unrelated_kept().await;
    assert_eq!(
        case.blobs.confirmations(),
        1,
        "the retention settings are confirmed once per pass"
    );
    assert_eq!(
        case.blobs.present_at_confirmation(),
        Vec::<BlobKey>::new(),
        "the retention settings are confirmed after every key was deleted"
    );
}

#[tokio::test]
async fn a_failed_delete_keeps_its_own_reason_when_the_retention_check_fails_too() {
    let case = Case::new().await;
    case.blobs.fail_delete.lock().insert(case.first.key);
    case.blobs
        .retention_unreadable
        .store(true, Ordering::SeqCst);

    let report = case.pass().await;

    assert_eq!(
        states(&report),
        vec![
            (
                case.first,
                BlobState::Unconfirmed(BlobUnconfirmed::DeleteFailed)
            ),
            (
                case.second,
                BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
            )
        ]
    );
    assert!(!report.blobs_removed());
    assert_eq!(case.blobs.confirmations(), 1);
    case.assert_unrelated_kept().await;

    case.blobs.heal();
    assert!(case.pass().await.blobs_removed());
}

#[tokio::test]
async fn unconfirmed_retention_keeps_every_key_unconfirmed_until_it_is_confirmed() {
    let case = Case::new().await;
    case.blobs
        .retention_unreadable
        .store(true, Ordering::SeqCst);

    let report = case.pass().await;

    assert_eq!(
        states(&report),
        vec![
            (
                case.first,
                BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
            ),
            (
                case.second,
                BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
            )
        ]
    );
    assert!(!report.blobs_removed());
    assert_eq!(report.unconfirmed().count(), 2);
    // The latest key is already gone, which alone proves nothing.
    case.assert_missing(&case.first).await;
    case.assert_missing(&case.second).await;
    case.assert_unrelated_kept().await;
    assert_eq!(case.blobs.confirmations(), 1);

    case.blobs.heal();
    let retried = case.pass().await;
    assert!(retried.blobs_removed());
    assert!(retried
        .blobs
        .iter()
        .all(|blob| blob.state == BlobState::Removed));
}

#[tokio::test]
async fn one_failed_delete_leaves_only_that_key_unconfirmed_and_a_retry_completes() {
    let case = Case::new().await;
    case.blobs.fail_delete.lock().insert(case.first.key);

    let report = case.pass().await;

    assert_eq!(
        states(&report),
        vec![
            (
                case.first,
                BlobState::Unconfirmed(BlobUnconfirmed::DeleteFailed)
            ),
            (case.second, BlobState::Removed)
        ]
    );
    assert!(
        !report.blobs_removed(),
        "the newest key being gone does not complete the removal"
    );
    assert_eq!(
        report
            .unconfirmed()
            .map(|blob| blob.blob)
            .collect::<Vec<_>>(),
        vec![case.first]
    );
    case.blobs.stored(&case.first).await.unwrap();
    case.assert_missing(&case.second).await;
    case.assert_unrelated_kept().await;

    case.blobs.heal();
    let retried = case.pass().await;
    let again = case.pass().await;
    assert!(retried.blobs_removed());
    assert_eq!(retried, again, "a repeated pass reaches the same report");
    assert_eq!(
        states(&retried),
        vec![
            (case.first, BlobState::Removed),
            (case.second, BlobState::Removed)
        ]
    );
    case.assert_missing(&case.first).await;
    case.assert_missing(&case.second).await;
    case.assert_unrelated_kept().await;
}

#[tokio::test]
async fn a_delete_that_did_nothing_or_an_unreadable_check_is_not_removed() {
    let case = Case::new().await;
    case.blobs.noop_delete.lock().insert(case.first.key);
    case.blobs.fail_get.lock().insert(case.second.key);

    let report = case.pass().await;

    assert_eq!(
        states(&report),
        vec![
            (
                case.first,
                BlobState::Unconfirmed(BlobUnconfirmed::StillStored)
            ),
            (
                case.second,
                BlobState::Unconfirmed(BlobUnconfirmed::Unreadable)
            )
        ]
    );
    assert!(!report.blobs_removed());
    assert_eq!(
        case.blobs.confirmations(),
        0,
        "nothing was confirmed absent, so no retention check is claimed"
    );

    case.blobs.heal();
    assert!(case.pass().await.blobs_removed());
}

#[tokio::test]
async fn bytes_that_do_not_match_the_reference_are_still_stored() {
    let w = World::new().await;
    let blobs = Faulty::default();
    let expected = BlobRef::of(key(1), &payload("what the ledger names"));
    // The key holds other bytes, and the delete reports success without
    // removing them.
    blobs.put(key(1), payload("something else")).await.unwrap();
    blobs.noop_delete.lock().insert(key(1));
    let m = w.register(1, &[expected]).await;
    let cause = w.request(0x7001, m).await;

    let report = erase_blobs(&blobs, &w.targets(cause).await).await;

    assert_eq!(
        report
            .blobs
            .iter()
            .map(|blob| blob.state)
            .collect::<Vec<_>>(),
        vec![BlobState::Unconfirmed(BlobUnconfirmed::StillStored)]
    );
    assert!(!report.blobs_removed());
}

#[tokio::test]
async fn a_material_without_a_file_has_nothing_to_remove_and_asks_nothing_of_the_store() {
    let w = World::new().await;
    let blobs = Faulty::default();
    let text = w.register(1, &[]).await;
    let cause = w.request(0x7001, text).await;

    let report = erase_blobs(&blobs, &w.targets(cause).await).await;

    assert!(report.blobs.is_empty());
    assert!(report.blobs_removed());
    assert_eq!(blobs.confirmations(), 0);
}
