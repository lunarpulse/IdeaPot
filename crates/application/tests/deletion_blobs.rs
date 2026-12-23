// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The bytes of every revision of a file original: a deletion request lists
//! one blob per revision (each uploaded under its own key), and `erase_blobs`
//! removes each key, reads the store again, and only then, after the store's
//! retention settings were confirmed in the same pass and the key's own
//! version history was proven empty, reports it removed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use ideapot_application::attachment_lifecycle::AttachmentLifecycle;
use ideapot_application::services::attachments::{
    store_revision_attachment, RevisionUploadError, RevisionUploadPorts, StoreAttachmentPorts,
};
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

/// What a pass asked the store to prove, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    /// The version history of one key.
    Key(BlobKey),
    /// The bucket's retention settings.
    Bucket,
}

/// A blob store that fails, does nothing, or cannot be read on demand, holds a
/// key's history on demand, and counts how often the retention settings were
/// asked for.
#[derive(Default)]
struct Faulty {
    inner: MemoryBlobStore,
    fail_delete: Mutex<BTreeSet<BlobKey>>,
    noop_delete: Mutex<BTreeSet<BlobKey>>,
    fail_get: Mutex<BTreeSet<BlobKey>>,
    /// Keys whose history shows a version or delete marker (`Integrity`).
    retained: Mutex<BTreeSet<BlobKey>>,
    /// Keys whose history cannot be read to the end (`Storage`).
    unreadable: Mutex<BTreeSet<BlobKey>>,
    retention_unreadable: AtomicBool,
    confirmations: AtomicUsize,
    asked: Mutex<Vec<Asked>>,
    /// The watched keys still stored when their key proof ran.
    stored_at_key_proof: Mutex<Vec<BlobKey>>,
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

    /// Everything a pass asked the store to prove, in order.
    fn asked(&self) -> Vec<Asked> {
        self.asked.lock().clone()
    }

    /// The keys a pass asked a history proof for, in order.
    fn key_proofs(&self) -> Vec<BlobKey> {
        self.asked()
            .into_iter()
            .filter_map(|asked| match asked {
                Asked::Key(key) => Some(key),
                Asked::Bucket => None,
            })
            .collect()
    }

    /// The watched keys that were still stored when their key proof ran.
    fn stored_at_key_proof(&self) -> Vec<BlobKey> {
        self.stored_at_key_proof.lock().clone()
    }

    /// Clears every injected fault.
    fn heal(&self) {
        self.fail_delete.lock().clear();
        self.noop_delete.lock().clear();
        self.fail_get.lock().clear();
        self.retained.lock().clear();
        self.unreadable.lock().clear();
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
    async fn confirm_key_unretained(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        self.asked.lock().push(Asked::Key(*key));
        let watched = self.watched.lock().clone();
        for blob in watched.iter().filter(|blob| blob.key == *key) {
            if self.inner.get(blob).await.is_ok() {
                self.stored_at_key_proof.lock().push(*key);
            }
        }
        if self.unreadable.lock().contains(key) {
            return Err(BlobStoreError::Storage("injected history failure".into()));
        }
        if self.retained.lock().contains(key) {
            return Err(BlobStoreError::Integrity(
                "injected version under the key".into(),
            ));
        }
        Ok(())
    }

    async fn confirm_unretained(&self) -> Result<(), BlobStoreError> {
        self.asked.lock().push(Asked::Bucket);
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

    /// Registers a direct offline record (no file) and corrects it as a second
    /// version that carries `scan`, as the workbench command does.
    async fn register_corrected_record(&self, number: u128, scan: BlobRef) -> Uuid {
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
                attachment: None,
                offline: Some(OfflineRecord {
                    kind: OfflineKind::Record,
                    participation_context: reference(base + 3),
                }),
                connector: None,
            }),
            vec![
                ContentWrite {
                    reference: reference(base + 1),
                    body: format!("Title {number}"),
                },
                ContentWrite {
                    reference: reference(base + 2),
                    body: "[quote]\nFirst reading".into(),
                },
                ContentWrite {
                    reference: reference(base + 3),
                    body: "Mina (chair)".into(),
                },
            ],
        )
        .await;
        self.append(
            material,
            1,
            DomainEvent::MaterialRevised(MaterialRevised {
                schema_version: 1,
                material_id: material,
                topic_id: self.topic,
                version: 2,
                body: reference(base + 4),
                reason: reference(base + 5),
                revised_by: id(OWNER),
                attachment: Some(MaterialAttachment {
                    extraction: ExtractionState::Unconfirmed,
                    ..pdf(scan)
                }),
                connector: None,
            }),
            vec![
                ContentWrite {
                    reference: reference(base + 4),
                    body: "[quote]\nCorrected reading".into(),
                },
                ContentWrite {
                    reference: reference(base + 5),
                    body: "Checked the paper record".into(),
                },
            ],
        )
        .await;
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
async fn the_scan_of_a_corrected_direct_record_is_listed_and_removed_with_it() {
    let w = World::new().await;
    let blobs = Faulty::default();
    let scan = blobs.put(key(1), payload("scan")).await.unwrap();
    blobs.watched.lock().push(scan);
    let record = w.register_corrected_record(1, scan).await;
    let cause = w.request(0x7001, record).await;
    let targets = w.targets(cause).await;
    assert!(
        targets
            .targets()
            .iter()
            .any(|target| target.blob == Some(scan) && target.material_version == 2),
        "the corrected version's file is a removal target"
    );
    let report = erase_blobs(&blobs, &targets).await;
    assert_eq!(states(&report), vec![(scan, BlobState::Removed)]);
    assert_eq!(
        blobs.stored(&scan).await,
        Err(BlobStoreError::Missing(scan.key))
    );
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
    assert_eq!(
        case.blobs.stored_at_key_proof(),
        Vec::<BlobKey>::new(),
        "a key's history is proven only after the key reads as missing"
    );
    assert_eq!(
        case.blobs.asked(),
        vec![
            Asked::Key(case.first.key),
            Asked::Key(case.second.key),
            Asked::Bucket
        ],
        "every key is proven, then the bucket is confirmed once"
    );
}

#[tokio::test]
async fn a_key_with_a_version_under_it_is_still_stored_and_the_other_key_is_removed() {
    let case = Case::new().await;
    case.blobs.retained.lock().insert(case.first.key);

    let report = case.pass().await;

    assert_eq!(
        states(&report),
        vec![
            (
                case.first,
                BlobState::Unconfirmed(BlobUnconfirmed::StillStored)
            ),
            (case.second, BlobState::Removed)
        ]
    );
    assert!(!report.blobs_removed());
    // The key reads as absent, which alone proves nothing.
    case.assert_missing(&case.first).await;
    case.assert_missing(&case.second).await;
    case.assert_unrelated_kept().await;
    assert_eq!(
        case.blobs.key_proofs(),
        vec![case.first.key, case.second.key],
        "one key's failure does not stop the next key's proof"
    );
    assert_eq!(case.blobs.confirmations(), 1);

    case.blobs.heal();
    assert!(case.pass().await.blobs_removed());
}

#[tokio::test]
async fn a_key_whose_history_cannot_be_read_is_unverified_and_the_other_key_is_removed() {
    let case = Case::new().await;
    case.blobs.unreadable.lock().insert(case.second.key);

    let report = case.pass().await;

    assert_eq!(
        states(&report),
        vec![
            (case.first, BlobState::Removed),
            (
                case.second,
                BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
            )
        ]
    );
    assert!(
        !report.blobs_removed(),
        "an unproven history is never reported removed"
    );
    case.assert_missing(&case.first).await;
    case.assert_missing(&case.second).await;
    case.assert_unrelated_kept().await;

    case.blobs.heal();
    let retried = case.pass().await;
    assert!(retried.blobs_removed());
    assert_eq!(retried, case.pass().await);
}

#[tokio::test]
async fn a_key_proof_that_fails_and_a_bucket_check_that_fails_leave_every_key_unconfirmed() {
    let case = Case::new().await;
    case.blobs.retained.lock().insert(case.first.key);
    case.blobs
        .retention_unreadable
        .store(true, Ordering::SeqCst);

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
                BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
            )
        ]
    );
    assert!(!report.blobs_removed());
    assert_eq!(case.blobs.confirmations(), 1);

    case.blobs.heal();
    assert!(case.pass().await.blobs_removed());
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
        case.blobs.key_proofs(),
        vec![case.second.key],
        "a key whose delete failed is not asked for its history"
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
    assert_eq!(
        case.blobs.key_proofs(),
        Vec::<BlobKey>::new(),
        "a key that does not read as missing is not asked for its history"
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

/// The reservation of every upload below expires here; a pass judges "now"
/// against it.
const EXPIRES: i64 = 5_000_000;
const BEFORE_EXPIRY: i64 = EXPIRES - 1;

/// Material M with one committed file, uploads reserved *before* M's deletion
/// request: R1 for M (stored bytes), R2 for the unrelated material U, R3 for
/// nobody. The request commits last, as one that lands between an upload and
/// its revision commit does.
struct UploadCase {
    w: World,
    blobs: Arc<Faulty>,
    cause: Uuid,
    committed: BlobRef,
    for_m: BlobRef,
    for_u: BlobRef,
    untargeted: BlobRef,
    for_m_bytes: Vec<u8>,
}

impl UploadCase {
    async fn new() -> Self {
        let w = World::new().await;
        let blobs = Arc::new(Faulty::default());
        let committed = blobs.put(key(1), payload("committed")).await.unwrap();
        let unrelated = blobs.put(key(2), payload("unrelated")).await.unwrap();
        let m = w.register(1, &[committed]).await;
        let u = w.register(2, &[unrelated]).await;
        let for_m_bytes = payload("revision on its way");
        let mut stored = Vec::new();
        for (number, target, marker) in [(10, Some(m), "r1"), (11, Some(u), "r2"), (12, None, "r3")]
        {
            let bytes = if number == 10 {
                for_m_bytes.clone()
            } else {
                payload(marker)
            };
            w.store
                .reserve_attachment(&AttachmentReservation {
                    key: key(number),
                    principal_id: id(OWNER),
                    topic_id: w.topic,
                    state: ReservationState::Reserved,
                    reserved_at_micros: 1,
                    expires_at_micros: EXPIRES,
                    target_material_id: target,
                })
                .await
                .unwrap();
            stored.push(blobs.put(key(number), bytes).await.unwrap());
        }
        let cause = w.request(0x7001, m).await;
        Self {
            w,
            blobs,
            cause,
            committed,
            for_m: stored[0],
            for_u: stored[1],
            untargeted: stored[2],
            for_m_bytes,
        }
    }

    /// One pass as a retry runs it, judged at `now_micros`.
    async fn pass_at(&self, now_micros: i64) -> BlobErasureReport {
        let targets = self
            .w
            .targets(self.cause)
            .await
            .with_reserved_uploads(self.w.store.as_ref(), self.w.store.as_ref(), now_micros)
            .await
            .unwrap();
        erase_blobs(self.blobs.as_ref(), &targets).await
    }

    fn upload_states(report: &BlobErasureReport) -> Vec<(BlobKey, BlobState)> {
        report
            .uploads
            .iter()
            .map(|upload| (upload.key, upload.state))
            .collect()
    }

    async fn assert_controls_untouched(&self) {
        for (blob, name) in [(&self.for_u, "r2"), (&self.untargeted, "r3")] {
            self.blobs
                .stored(blob)
                .await
                .unwrap_or_else(|_| panic!("{name}: another upload's bytes are not touched"));
            assert_eq!(
                self.w
                    .store
                    .reservation(&blob.key)
                    .await
                    .unwrap()
                    .unwrap()
                    .state,
                ReservationState::Reserved,
                "{name}: its reservation is not touched"
            );
        }
    }
}

#[tokio::test]
async fn an_unexpired_upload_is_deleted_and_proven_absent_but_not_removed_until_it_expires() {
    let case = UploadCase::new().await;
    assert_eq!(
        case.w
            .store
            .reservation(&case.for_m.key)
            .await
            .unwrap()
            .unwrap()
            .state,
        ReservationState::Reclaiming,
        "the request moved the upload reserved for its material"
    );

    let report = case.pass_at(BEFORE_EXPIRY).await;

    assert_eq!(
        UploadCase::upload_states(&report),
        vec![(
            case.for_m.key,
            BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
        )],
        "a write that began under the reservation may still land"
    );
    assert_eq!(
        states(&report),
        vec![(case.committed, BlobState::Removed)],
        "the committed original is judged as before"
    );
    assert!(!report.blobs_removed());
    assert_eq!(report.unconfirmed().count(), 0);
    assert_eq!(report.unconfirmed_uploads().count(), 1);
    // Deleted at once, read as absent and proven absent.
    assert_eq!(
        case.blobs.stored(&case.for_m).await,
        Err(BlobStoreError::Missing(case.for_m.key))
    );
    assert_eq!(
        case.blobs.key_proofs(),
        vec![case.committed.key, case.for_m.key],
        "the upload's key gets the same history proof as a ledger key"
    );
    assert_eq!(case.blobs.confirmations(), 1);
    case.assert_controls_untouched().await;

    let ended = case.pass_at(EXPIRES).await;
    assert_eq!(
        UploadCase::upload_states(&ended),
        vec![(case.for_m.key, BlobState::Removed)]
    );
    assert!(ended.blobs_removed());
    assert_eq!(ended.unconfirmed_uploads().count(), 0);
    assert_eq!(ended, case.pass_at(EXPIRES + 1).await);
    case.assert_controls_untouched().await;
}

#[tokio::test]
async fn a_write_that_lands_after_the_pass_is_removed_by_the_pass_after_expiry() {
    let case = UploadCase::new().await;
    assert!(!case.pass_at(BEFORE_EXPIRY).await.blobs_removed());

    // The upload that was in flight puts its bytes after the delete.
    case.blobs
        .put(case.for_m.key, case.for_m_bytes.clone())
        .await
        .unwrap();
    let still_open = case.pass_at(BEFORE_EXPIRY).await;
    assert!(!still_open.blobs_removed());
    assert_eq!(
        UploadCase::upload_states(&still_open),
        vec![(
            case.for_m.key,
            BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
        )]
    );

    case.blobs
        .put(case.for_m.key, case.for_m_bytes.clone())
        .await
        .unwrap();
    let ended = case.pass_at(EXPIRES).await;
    assert!(ended.blobs_removed());
    assert_eq!(
        case.blobs.stored(&case.for_m).await,
        Err(BlobStoreError::Missing(case.for_m.key)),
        "the late bytes are gone once no write can follow"
    );
    case.assert_controls_untouched().await;
}

#[tokio::test]
async fn an_expired_upload_with_a_version_under_its_key_is_still_stored() {
    let case = UploadCase::new().await;
    case.blobs.retained.lock().insert(case.for_m.key);

    let report = case.pass_at(EXPIRES).await;

    assert_eq!(
        UploadCase::upload_states(&report),
        vec![(
            case.for_m.key,
            BlobState::Unconfirmed(BlobUnconfirmed::StillStored)
        )]
    );
    assert!(!report.blobs_removed());
    assert_eq!(
        report
            .blobs
            .iter()
            .map(|blob| blob.state)
            .collect::<Vec<_>>(),
        vec![BlobState::Removed],
        "one key's failure does not stop the others"
    );
    case.assert_controls_untouched().await;

    case.blobs.heal();
    assert!(case.pass_at(EXPIRES).await.blobs_removed());
}

#[tokio::test]
async fn an_expired_upload_whose_history_cannot_be_read_or_that_cannot_be_deleted_is_not_removed() {
    let case = UploadCase::new().await;
    case.blobs.unreadable.lock().insert(case.for_m.key);
    let unverified = case.pass_at(EXPIRES).await;
    assert_eq!(
        UploadCase::upload_states(&unverified),
        vec![(
            case.for_m.key,
            BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
        )]
    );
    assert!(!unverified.blobs_removed());

    case.blobs.heal();
    case.blobs
        .put(case.for_m.key, case.for_m_bytes.clone())
        .await
        .unwrap();
    case.blobs.fail_delete.lock().insert(case.for_m.key);
    let failed = case.pass_at(EXPIRES).await;
    assert_eq!(
        UploadCase::upload_states(&failed),
        vec![(
            case.for_m.key,
            BlobState::Unconfirmed(BlobUnconfirmed::DeleteFailed)
        )]
    );
    assert!(!failed.blobs_removed());
    case.blobs.stored(&case.for_m).await.unwrap();
    case.assert_controls_untouched().await;

    case.blobs.heal();
    assert!(case.pass_at(EXPIRES).await.blobs_removed());
    case.assert_controls_untouched().await;
}

#[tokio::test]
async fn an_expired_upload_that_keeps_its_bytes_after_a_delete_or_bucket_check_is_not_removed() {
    let case = UploadCase::new().await;
    case.blobs.noop_delete.lock().insert(case.for_m.key);
    let kept = case.pass_at(EXPIRES).await;
    assert_eq!(
        UploadCase::upload_states(&kept),
        vec![(
            case.for_m.key,
            BlobState::Unconfirmed(BlobUnconfirmed::StillStored)
        )],
        "a key that still returns bytes is never removed, whatever its reservation says"
    );

    case.blobs.heal();
    case.blobs
        .retention_unreadable
        .store(true, Ordering::SeqCst);
    let unconfirmed = case.pass_at(EXPIRES).await;
    assert_eq!(
        UploadCase::upload_states(&unconfirmed),
        vec![(
            case.for_m.key,
            BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
        )]
    );
    assert_eq!(
        unconfirmed.blobs[0].state,
        BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
    );

    case.blobs.heal();
    assert!(case.pass_at(EXPIRES).await.blobs_removed());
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

/// The key the one revision upload of an `outstanding_put_` test reserves:
/// the first `next_uuid` of the case's own id source.
const WATCHED_SEED: u64 = 9000;

/// A blob store whose `put` of the watched key reports that it started and
/// then waits until it is released; every other call goes to `Faulty`.
struct Gated {
    inner: Faulty,
    watched: BlobKey,
    started: tokio::sync::Notify,
    release: tokio::sync::Notify,
    /// How often the watched key's `put` was entered.
    puts: AtomicUsize,
}

impl Gated {
    fn new(watched: BlobKey) -> Self {
        Self {
            inner: Faulty::default(),
            watched,
            started: tokio::sync::Notify::new(),
            release: tokio::sync::Notify::new(),
            puts: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl BlobStorePort for Gated {
    async fn put(&self, blob_key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        if blob_key == self.watched {
            self.puts.fetch_add(1, Ordering::SeqCst);
            self.started.notify_one();
            self.release.notified().await;
        }
        self.inner.put(blob_key, bytes).await
    }

    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        self.inner.get(reference).await
    }

    async fn delete(&self, blob_key: &BlobKey) -> Result<(), BlobStoreError> {
        self.inner.delete(blob_key).await
    }
}

#[async_trait]
impl BlobEraserPort for Gated {
    async fn confirm_key_unretained(&self, blob_key: &BlobKey) -> Result<(), BlobStoreError> {
        self.inner.confirm_key_unretained(blob_key).await
    }

    async fn confirm_unretained(&self) -> Result<(), BlobStoreError> {
        self.inner.confirm_unretained().await
    }
}

/// Material M and an unrelated material U (both registered text materials of
/// the registrant), one reservation of U with stored bytes, and a revision
/// upload of M that the gated store can hold inside its `put`. The clock
/// starts at 1 s and the reservation TTL is 2 s, so the reservation expires
/// at 3 s.
struct PutCase {
    w: World,
    gated: Gated,
    ids: FakeId,
    lifecycle: AttachmentLifecycle,
    material: Uuid,
    watched: BlobKey,
    bystander: BlobRef,
}

impl PutCase {
    async fn new() -> Self {
        let w = World::new().await;
        let watched = BlobKey(id(u128::from(WATCHED_SEED)));
        let gated = Gated::new(watched);
        let material = w.register(1, &[]).await;
        let other = w.register(2, &[]).await;
        w.store
            .reserve_attachment(&AttachmentReservation {
                key: key(20),
                principal_id: id(OWNER),
                topic_id: w.topic,
                state: ReservationState::Reserved,
                reserved_at_micros: 1,
                expires_at_micros: 60_000_000,
                target_material_id: Some(other),
            })
            .await
            .unwrap();
        let bystander = gated.put(key(20), payload("bystander")).await.unwrap();
        Self {
            w,
            gated,
            ids: FakeId::new(900, WATCHED_SEED),
            lifecycle: AttachmentLifecycle::parse(
                r#"{"version":1,"reservation_ttl_seconds":2,"cleanup_interval_seconds":1,"cleanup_batch_size":10}"#,
            )
            .unwrap(),
            material,
            watched,
            bystander,
        }
    }

    /// The real revision upload of M by its registrant.
    async fn upload(&self) -> Result<BlobRef, RevisionUploadError> {
        store_revision_attachment(
            &StoreAttachmentPorts {
                content: self.w.store.as_ref(),
                blobs: &self.gated,
                ids: &self.ids,
                clock: &self.w.clock,
                lifecycle: &self.lifecycle,
            },
            RevisionUploadPorts {
                commit: self.w.store.as_ref(),
                reads: self.w.store.as_ref(),
            },
            id(OWNER),
            self.w.topic,
            self.material,
            payload("late revision"),
        )
        .await
    }

    /// The upload key as a store probe: no bytes, only the key.
    fn probe(&self) -> BlobRef {
        BlobRef::of(self.watched, &[])
    }

    async fn reservation_state(&self, blob_key: &BlobKey) -> ReservationState {
        self.w
            .store
            .reservation(blob_key)
            .await
            .unwrap()
            .unwrap()
            .state
    }

    /// One pass as a retry runs it, judged at the clock's current time.
    async fn pass(&self, cause: Uuid) -> BlobErasureReport {
        let targets = self
            .w
            .targets(cause)
            .await
            .with_reserved_uploads(
                self.w.store.as_ref(),
                self.w.store.as_ref(),
                self.w.clock.now_micros(),
            )
            .await
            .unwrap();
        erase_blobs(&self.gated, &targets).await
    }

    async fn assert_bystander_untouched(&self) {
        self.gated
            .inner
            .stored(&self.bystander)
            .await
            .expect("the unrelated reservation's bytes are not touched");
        assert_eq!(
            self.reservation_state(&self.bystander.key).await,
            ReservationState::Reserved,
            "the unrelated reservation is not touched"
        );
    }
}

#[tokio::test]
async fn outstanding_put_keeps_an_expired_upload_unconfirmed_and_a_released_put_is_refused() {
    let case = PutCase::new().await;
    let upload_key = case.watched;

    let writer = case.upload();
    let controller = async {
        case.gated.started.notified().await;
        assert_eq!(
            case.reservation_state(&upload_key).await,
            ReservationState::Reserved,
            "the put began under a live reservation"
        );
        let cause = case.w.request(0x7001, case.material).await;
        assert_eq!(
            case.reservation_state(&upload_key).await,
            ReservationState::Reclaiming,
            "the request moved the upload reserved for its material"
        );

        // Past the TTL: expiry alone does not end a write that is still in `put`.
        case.w.clock.set_time(10_000);
        let paused = case.pass(cause).await;
        assert_eq!(
            UploadCase::upload_states(&paused),
            vec![(
                upload_key,
                BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
            )],
            "an outstanding put keeps the expired upload unverified"
        );
        assert!(!paused.blobs_removed());
        case.assert_bystander_untouched().await;

        case.gated.release.notify_one();
        cause
    };
    let (uploaded, cause) = tokio::join!(writer, controller);

    assert_eq!(
        uploaded,
        Err(RevisionUploadError::NotRevisable),
        "a put that lost the race to the request is refused"
    );
    assert_ne!(
        case.reservation_state(&upload_key).await,
        ReservationState::Reserved,
        "the reservation stays fenced, so no revision can commit it"
    );
    assert_eq!(
        case.gated.inner.stored(&case.probe()).await,
        Err(BlobStoreError::Missing(upload_key)),
        "the writer removed its own late bytes"
    );

    let confirmed = case.pass(cause).await;
    assert_eq!(
        UploadCase::upload_states(&confirmed),
        vec![(upload_key, BlobState::Removed)]
    );
    assert!(confirmed.blobs_removed());
    assert_eq!(confirmed, case.pass(cause).await);
    assert_eq!(
        case.gated.inner.stored(&case.probe()).await,
        Err(BlobStoreError::Missing(upload_key))
    );
    case.assert_bystander_untouched().await;
}

#[tokio::test]
async fn outstanding_put_is_never_started_once_the_request_committed() {
    let case = PutCase::new().await;
    let upload_key = case.watched;

    // The test holds the key's write guard, as an earlier writer would.
    let write_guard = case
        .w
        .store
        .acquire_command_guard(&IdempotencyKey {
            principal_id: Uuid::nil(),
            command_type: "AttachmentUploadWrite".into(),
            scope_marker: "attachment-upload".into(),
            key: upload_key.0,
        })
        .await
        .unwrap();

    let writer = case.upload();
    let controller = async {
        let mut reserved = false;
        for _ in 0..1_000 {
            if case
                .w
                .store
                .reservation(&upload_key)
                .await
                .unwrap()
                .is_some()
            {
                reserved = true;
                break;
            }
            tokio::task::yield_now().await;
        }
        assert!(
            reserved,
            "the upload reserved its key and waits for the guard"
        );
        case.w.request(0x7001, case.material).await;
        assert_eq!(
            case.reservation_state(&upload_key).await,
            ReservationState::Reclaiming,
            "the request moved the upload reserved for its material"
        );
        drop(write_guard);
        // A put that starts anyway must finish, so a regression fails the
        // assertions below instead of hanging the test.
        case.gated.release.notify_one();
    };
    let (uploaded, ()) = tokio::join!(writer, controller);

    assert_eq!(uploaded, Err(RevisionUploadError::NotRevisable));
    assert_eq!(
        case.gated.puts.load(Ordering::SeqCst),
        0,
        "no put starts under a reservation the request fenced"
    );
    assert_eq!(
        case.gated.inner.stored(&case.probe()).await,
        Err(BlobStoreError::Missing(upload_key))
    );
    case.assert_bystander_untouched().await;
}

#[tokio::test]
async fn outstanding_put_expired_reservation_that_is_still_reserved_is_not_ended() {
    let case = PutCase::new().await;
    let cause = case.w.request(0x7001, case.material).await;
    // Reserved after the request committed, so no commit moved it to
    // `Reclaiming`: a writer may still start under it.
    let late = key(30);
    case.w
        .store
        .reserve_attachment(&AttachmentReservation {
            key: late,
            principal_id: id(OWNER),
            topic_id: case.w.topic,
            state: ReservationState::Reserved,
            reserved_at_micros: 1,
            expires_at_micros: 3_000_000,
            target_material_id: Some(case.material),
        })
        .await
        .unwrap();
    case.gated.put(late, payload("late bytes")).await.unwrap();
    case.w.clock.set_time(10_000);

    let report = case.pass(cause).await;

    assert_eq!(
        UploadCase::upload_states(&report),
        vec![(
            late,
            BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
        )],
        "an expired reservation that is still reserved is never a write that ended"
    );
    assert!(!report.blobs_removed());
    case.assert_bystander_untouched().await;
}

#[tokio::test]
async fn outstanding_put_of_a_writer_that_is_gone_keeps_the_deletion_incomplete_whatever_the_store_does_later(
) {
    let case = PutCase::new().await;
    let upload_key = case.watched;

    let mut writer = Box::pin(case.upload());
    tokio::select! {
        done = &mut writer => panic!("the put is gated, yet the upload ended: {done:?}"),
        () = case.gated.started.notified() => {}
    }
    let cause = case.w.request(0x7001, case.material).await;
    assert_eq!(
        case.reservation_state(&upload_key).await,
        ReservationState::Reclaiming
    );

    // The writer dies with its put outstanding.
    drop(writer);
    case.w.clock.set_time(10_000);
    let unknown = BlobState::Unconfirmed(BlobUnconfirmed::UploadOutcomeUnknown);

    // The remote put had not landed yet: the key reads absent, and still the
    // deletion is not complete, because the put may be applied later.
    let first = case.pass(cause).await;
    assert_eq!(
        UploadCase::upload_states(&first),
        vec![(upload_key, unknown)],
        "an upload whose put outcome is unknown is never confirmed removed"
    );
    assert!(!first.blobs_removed());

    // The store completes the dead writer's put after the pass ran.
    case.gated
        .inner
        .put(upload_key, payload("late revision"))
        .await
        .unwrap();
    // The probe carries no digest, so a stored object reads as `Integrity`.
    assert!(
        !matches!(
            case.gated.inner.stored(&case.probe()).await,
            Err(BlobStoreError::Missing(_))
        ),
        "the late put published the object"
    );
    let second = case.pass(cause).await;
    assert_eq!(
        UploadCase::upload_states(&second),
        vec![(upload_key, unknown)],
        "the pass removes the late object and still does not call the deletion complete"
    );
    assert!(!second.blobs_removed());
    assert_eq!(
        case.gated.inner.stored(&case.probe()).await,
        Err(BlobStoreError::Missing(upload_key)),
        "the next pass removed the late object"
    );

    // A put that lands after the last pass is again not reported as removed.
    case.gated
        .inner
        .put(upload_key, payload("late revision"))
        .await
        .unwrap();
    assert!(!case.pass(cause).await.blobs_removed());
    case.assert_bystander_untouched().await;
}

/// A commit port whose write-guard probe of one upload key first lets that
/// key's writer record its put and die: the writer took the guard, marked its
/// put and released the guard between the pass reading the reservation and
/// probing the guard.
struct WriterDiesAtProbe {
    store: Arc<MemoryCommitPort>,
    key: BlobKey,
}

#[async_trait]
impl CommitPort for WriterDiesAtProbe {
    async fn acquire_command_guard(
        &self,
        guard_key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        if guard_key.command_type == "AttachmentUploadWrite" {
            self.store.begin_upload_put(&self.key).await?;
        }
        self.store.acquire_command_guard(guard_key).await
    }

    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, ideapot_application::ports::PortError> {
        self.store
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.store.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.store.commit(batch).await
    }
}

#[tokio::test]
async fn a_put_marked_between_the_reservation_read_and_the_guard_probe_is_not_confirmed() {
    let case = PutCase::new().await;
    let upload_key = key(31);
    case.w
        .store
        .reserve_attachment(&AttachmentReservation {
            key: upload_key,
            principal_id: id(OWNER),
            topic_id: case.w.topic,
            state: ReservationState::Reserved,
            reserved_at_micros: 1,
            expires_at_micros: 3_000_000,
            target_material_id: Some(case.material),
        })
        .await
        .unwrap();
    let cause = case.w.request(0x7001, case.material).await;
    case.w.clock.set_time(10_000);
    let commit = WriterDiesAtProbe {
        store: case.w.store.clone(),
        key: upload_key,
    };

    let targets = case
        .w
        .targets(cause)
        .await
        .with_reserved_uploads(case.w.store.as_ref(), &commit, case.w.clock.now_micros())
        .await
        .unwrap();
    let report = erase_blobs(&case.gated, &targets).await;

    let state = UploadCase::upload_states(&report)
        .into_iter()
        .find(|(found, _)| *found == upload_key)
        .map(|(_, state)| state);
    assert_eq!(
        state,
        Some(BlobState::Unconfirmed(
            BlobUnconfirmed::UploadOutcomeUnknown
        )),
        "a marker recorded before the probe released the guard must be seen"
    );
    assert!(!report.blobs_removed());
}
