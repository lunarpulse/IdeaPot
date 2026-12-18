// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Whether one deletion request is complete (8.8): derived by reading, never
//! stored. The request's stored text and file bytes, the trace of AI outputs,
//! the recovery record's reflection and the operator's statements about
//! backup and provider copies are summed; one missing piece is a closed
//! reason, and an export that already left the product is shown without being
//! counted or taken back.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use ideapot_application::recovery::{EffectKind, RecoveryEffect};
use ideapot_application::recovery_erasure::{
    erase_restored, RestoredErasure, RestoredErasurePorts,
};
use ideapot_application::recovery_replay::{gate, ReplayPorts, VerifiedRecord};
use ideapot_application::testkit::{
    blob_memory::MemoryBlobStore,
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
    extraction_stub::StubExtractionPort,
    panic_adapters::PanicId,
    recovery_memory::MemoryRecoveryRecord,
    retention_memory::MemoryRetention,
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
const HOUR: i64 = 3_600_000_000;
const DAY: i64 = 86_400_000_000;
/// The clock of every retention scenario, in milliseconds.
const T0: i64 = 10_000_000;

/// A stored model answer with one line of text.
fn answer_text(line: &str) -> String {
    let mut answer = ModelAnswer::withheld();
    answer.stale.clear();
    answer.evidence = vec![line.into()];
    serde_json::to_string(&answer).unwrap()
}

fn unattested(kind: CopyKind) -> Blocker {
    Blocker::InventoryUnattested { kind }
}

fn retained(kind: CopyKind, label: &str, remaining: Remaining) -> Blocker {
    Blocker::CopyRetained {
        kind,
        label: label.into(),
        remaining,
    }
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

/// A verified record that holds each batch of `batches` in its own segment.
async fn record_of(installation: u128, batches: &[Vec<RecoveryEffect>]) -> VerifiedRecord {
    let record = MemoryRecoveryRecord::default();
    record.init(id(installation)).await.unwrap();
    for batch in batches {
        record.append(batch).await.unwrap();
    }
    gate(&record, None).await.unwrap()
}

/// The sequence of the segment that holds the `RequestAccepted` of `cause`.
fn accept_sequence(record: &VerifiedRecord, cause: Uuid) -> u64 {
    record
        .segments
        .iter()
        .find(|segment| {
            segment.effects.iter().any(|effect| {
                effect.kind == EffectKind::RequestAccepted && effect.cause_event_id == cause
            })
        })
        .expect("the record holds the acceptance")
        .sequence
}

/// A blob store that can keep a deleted key, cannot show its retention
/// settings, or shows a version under a key or no readable history of it, on
/// demand.
#[derive(Default)]
struct Faulty {
    inner: MemoryBlobStore,
    noop_delete: Mutex<Vec<BlobKey>>,
    retention_unreadable: AtomicBool,
    /// Every key's history shows a version or delete marker.
    key_retained: AtomicBool,
    /// Every key's history cannot be read to the end.
    key_history_unreadable: AtomicBool,
}

#[async_trait]
impl BlobStorePort for Faulty {
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        self.inner.put(key, bytes).await
    }

    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        self.inner.get(reference).await
    }

    async fn delete(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        if self.noop_delete.lock().contains(key) {
            return Ok(());
        }
        self.inner.delete(key).await
    }
}

#[async_trait]
impl BlobEraserPort for Faulty {
    async fn confirm_key_unretained(&self, _key: &BlobKey) -> Result<(), BlobStoreError> {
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
        if self.retention_unreadable.load(Ordering::SeqCst) {
            return Err(BlobStoreError::Storage("injected retention failure".into()));
        }
        Ok(())
    }
}

struct World {
    store: Arc<MemoryCommitPort>,
    recorder: Arc<MemoryRecoveryRecord>,
    tracker: MemoryRetention,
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
            tracker: MemoryRetention::new(),
            ids,
            clock,
            topic,
            fixture: AtomicU64::new(0),
        }
    }

    /// Moves the clock to `millis`.
    fn at(&self, millis: i64) {
        self.clock.set_time(millis);
    }

    fn now(&self) -> i64 {
        self.clock.now_micros()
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

    fn version_of(&self, stream: Uuid) -> u64 {
        self.store
            .events()
            .iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .count() as u64
    }

    /// Appends one fixture event to `stream` at its current version and
    /// returns its event id.
    async fn append(
        &self,
        stream: Uuid,
        event: DomainEvent,
        writes: Vec<ContentWrite>,
        recorded_at: i64,
    ) -> Uuid {
        let n = u128::from(self.fixture.fetch_add(1, Ordering::SeqCst));
        let event_id = id(0xE000_0000 + n);
        self.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version: self.version_of(stream),
                }],
                events: vec![RecordedDomainEvent {
                    header: ideapot_kernel::hashchain::EventHeader {
                        schema_version: 1,
                        event_id,
                        causation_id: id(0xdead),
                        correlation_id: id(0xdead),
                        actor: person(OWNER).actor,
                        recorded_at,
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
        event_id
    }

    /// Registers a material: a file whose first version holds `blobs[0]` and
    /// one revision per further blob, each its own key; no blobs registers a
    /// text material.
    async fn register(&self, number: u128, blobs: &[BlobRef]) -> Uuid {
        let material = id(0xA000 + number);
        let base = 0xA100 + number * 10;
        self.append(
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
            1,
        )
        .await;
        for (index, blob) in blobs.iter().enumerate().skip(1) {
            let revision = base + 3 + 2 * index as u128;
            self.append(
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
                1,
            )
            .await;
        }
        material
    }

    /// An AI output made before provenance was recorded: it names nothing it
    /// was made from, so whether it rests on any original is unknown.
    async fn legacy_turn(&self) {
        let session = id(0x5E55);
        self.append(
            session,
            DomainEvent::AiSession(AiSessionEvent::SessionOpened {
                session_id: session,
                topic_id: self.topic,
                owner_id: id(OWNER),
                title: reference(0x8001),
                purpose: reference(0x8002),
                question_limit: 10,
            }),
            vec![
                ContentWrite {
                    reference: reference(0x8001),
                    body: "Topic".into(),
                },
                ContentWrite {
                    reference: reference(0x8002),
                    body: "Purpose".into(),
                },
            ],
            1,
        )
        .await;
        self.append(
            session,
            DomainEvent::AiSession(AiSessionEvent::QuestionAnswered {
                session_id: session,
                owner_id: id(OWNER),
                question: reference(0x9010),
                answer: reference(0x9011),
            }),
            vec![
                ContentWrite {
                    reference: reference(0x9010),
                    body: "Question".into(),
                },
                ContentWrite {
                    reference: reference(0x9011),
                    body: answer_text("Legacy answer"),
                },
            ],
            1,
        )
        .await;
    }

    /// Requests the deletion of `material` and returns the request event.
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

    fn replay_ports(&self) -> ReplayPorts<'_> {
        ReplayPorts {
            commit: self.store.as_ref(),
            ledger: self.store.as_ref(),
            approvals: self.store.as_ref(),
            ids: &PanicId,
            clock: &self.clock,
        }
    }

    fn erasure<'a>(&'a self, blobs: Option<&'a dyn BlobEraserPort>) -> RestoredErasurePorts<'a> {
        RestoredErasurePorts {
            replay: self.replay_ports(),
            workbench: self.store.as_ref(),
            sessions: self.store.as_ref(),
            text: self.store.as_ref(),
            blobs,
        }
    }

    /// The verified recovery record the requests of this world wrote.
    async fn record(&self) -> VerifiedRecord {
        gate(self.recorder.as_ref(), None).await.unwrap()
    }

    /// Carries out the removal as a restore does and reads each request back.
    async fn remove(&self, blobs: Option<&dyn BlobEraserPort>) -> Vec<RestoredErasure> {
        let record = self.record().await;
        erase_restored(self.erasure(blobs), &record.effects())
            .await
            .unwrap()
    }

    /// The derived status of `cause`, with every port read-only: replaying
    /// would need an id, and no id port answers.
    async fn status(
        &self,
        cause: Uuid,
        blobs: Option<&dyn BlobEraserPort>,
        record: Option<&VerifiedRecord>,
    ) -> DeletionStatus {
        assess(
            self.erasure(blobs),
            &self.tracker,
            record,
            self.topic,
            cause,
        )
        .await
        .unwrap()
    }

    async fn register_copy(
        &self,
        cause: Uuid,
        kind: CopyKind,
        label: &str,
        retain_until: Option<i64>,
    ) -> Result<RetainedCopy, CopyError> {
        register_copy(&self.tracker, &self.clock, cause, kind, label, retain_until).await
    }

    async fn gone(
        &self,
        cause: Uuid,
        kind: CopyKind,
        label: &str,
        evidence: GoneEvidence,
    ) -> Result<RetainedCopy, CopyError> {
        confirm_copy_gone(&self.tracker, &self.clock, cause, kind, label, evidence).await
    }

    async fn attest(
        &self,
        cause: Uuid,
        kind: CopyKind,
        blobs: Option<&dyn BlobEraserPort>,
    ) -> Result<(), CopyError> {
        attest_inventory(self.erasure(blobs), &self.tracker, self.topic, cause, kind).await
    }

    async fn attest_both(&self, cause: Uuid, blobs: Option<&dyn BlobEraserPort>) {
        for kind in CopyKind::ALL {
            self.attest(cause, kind, blobs).await.unwrap();
        }
    }
}

/// Text material M and an unrelated one, with M's deletion requested.
struct Case {
    w: World,
    cause: Uuid,
}

impl Case {
    async fn text() -> Self {
        let w = World::new().await;
        let m = w.register(1, &[]).await;
        w.register(2, &[]).await;
        let cause = w.request(0x7001, m).await;
        Self { w, cause }
    }

    /// The same, with an AI output that names nothing it was made from.
    async fn text_with_untraced_output() -> Self {
        let w = World::new().await;
        let m = w.register(1, &[]).await;
        w.legacy_turn().await;
        let cause = w.request(0x7001, m).await;
        Self { w, cause }
    }
}

/// Material M with two file revisions under different keys and an unrelated
/// file, every blob stored, M's deletion requested.
struct FileCase {
    w: World,
    blobs: Arc<Faulty>,
    cause: Uuid,
    first: BlobRef,
    second: BlobRef,
}

impl FileCase {
    async fn new() -> Self {
        let w = World::new().await;
        let blobs = Arc::new(Faulty::default());
        let first = blobs.put(key(1), payload("revision one")).await.unwrap();
        let second = blobs.put(key(2), payload("revision two")).await.unwrap();
        let unrelated = blobs.put(key(3), payload("unrelated")).await.unwrap();
        let m = w.register(1, &[first, second]).await;
        w.register(2, &[unrelated]).await;
        let cause = w.request(0x7001, m).await;
        Self {
            w,
            blobs,
            cause,
            first,
            second,
        }
    }
}

#[tokio::test]
async fn the_request_is_complete_only_after_every_required_confirmation() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    let record = w.record().await;

    // Nothing is removed yet; the recovery record already holds the request.
    let before = w.status(cause, None, Some(&record)).await;
    assert!(!before.texts_removed && before.blobs_removed);
    assert!(matches!(before.record, RecordState::Durable { .. }));
    assert_eq!(
        before.blockers,
        vec![
            Blocker::TextsNotRemoved,
            unattested(CopyKind::Backup),
            unattested(CopyKind::Provider)
        ]
    );
    assert!(!before.complete());

    // Removed by reading; nobody stated the lists of copies yet. Zero
    // registered copies is not an empty list.
    assert!(w.remove(None).await.iter().all(RestoredErasure::confirmed));
    w.at(T0);
    let removed = w.status(cause, None, Some(&record)).await;
    assert!(removed.texts_removed && removed.blobs_removed);
    assert_eq!(removed.trace, TraceStatus::Complete);
    assert!(removed.copies.is_empty());
    assert_eq!(
        removed.blockers,
        vec![unattested(CopyKind::Backup), unattested(CopyKind::Provider)]
    );

    // A registered backup that is not confirmed gone.
    let end = w.now() + HOUR;
    w.register_copy(cause, CopyKind::Backup, "nightly-1", Some(end))
        .await
        .unwrap();
    let registered = w.status(cause, None, Some(&record)).await;
    assert_eq!(
        registered.blockers,
        vec![
            retained(
                CopyKind::Backup,
                "nightly-1",
                Remaining::Until { micros_left: HOUR }
            ),
            unattested(CopyKind::Backup),
            unattested(CopyKind::Provider)
        ]
    );

    // The statements come after the registration; the backup is the only
    // thing left.
    w.at(T0 + 1_000);
    w.attest_both(cause, None).await;
    let attested = w.status(cause, None, Some(&record)).await;
    assert_eq!(
        attested.blockers,
        vec![retained(
            CopyKind::Backup,
            "nightly-1",
            Remaining::Until {
                micros_left: HOUR - 1_000_000
            }
        )]
    );

    // Only the last required confirmation completes the request.
    w.gone(
        cause,
        CopyKind::Backup,
        "nightly-1",
        GoneEvidence::RemovedByOperator,
    )
    .await
    .unwrap();
    let done = w.status(cause, None, Some(&record)).await;
    assert!(done.blockers.is_empty());
    assert!(done.complete());
    assert_eq!(done.copies.len(), 1);
    assert_eq!(done.copies[0].remaining, None);
    assert_eq!(
        done.copies[0].gone.map(|gone| gone.evidence),
        Some(GoneEvidence::RemovedByOperator)
    );
    assert_eq!(
        done,
        w.status(cause, None, Some(&record)).await,
        "a second read of unchanged stores says the same"
    );
}

/// A registration that took its time before the operator's statement and
/// reached the store after it is a new copy the statement never covered: the
/// kind is unattested until a new statement, whatever time the row carries.
#[tokio::test]
async fn store_order_a_late_registration_ends_the_statement_it_was_stamped_before() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    let record = w.record().await;
    w.remove(None).await;
    w.at(T0);
    let stamped = w.now();
    w.at(T0 + 1_000);
    w.attest_both(cause, None).await;
    w.tracker
        .register(&RetainedCopy {
            request_event_id: cause,
            kind: CopyKind::Backup,
            label: "late-1".to_owned(),
            registered_at_micros: stamped,
            retain_until_micros: None,
            gone: None,
        })
        .await
        .unwrap();
    w.gone(
        cause,
        CopyKind::Backup,
        "late-1",
        GoneEvidence::RemovedByOperator,
    )
    .await
    .unwrap();
    let late = w.status(cause, None, Some(&record)).await;
    assert_eq!(late.blockers, vec![unattested(CopyKind::Backup)]);

    w.at(T0 + 2_000);
    w.attest(cause, CopyKind::Backup, None).await.unwrap();
    let again = w.status(cause, None, Some(&record)).await;
    assert!(again.blockers.is_empty(), "{:?}", again.blockers);
}

#[tokio::test]
async fn the_remaining_retention_is_until_elapsed_or_unknown_and_elapsed_needs_a_passed_end() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    let record = w.record().await;
    w.remove(None).await;
    w.at(T0);
    let base = w.now();
    let future_end = base + HOUR;
    let soon_end = base + 10_000_000;
    let edge_end = base + 20_000_000;
    for (label, end) in [
        ("future", Some(future_end)),
        ("soon", Some(soon_end)),
        ("unknown", None),
        ("edge", Some(edge_end)),
    ] {
        w.register_copy(cause, CopyKind::Backup, label, end)
            .await
            .unwrap();
    }
    w.at(T0 + 1_000);
    w.attest_both(cause, None).await;

    // Twenty seconds after the registrations.
    w.at(T0 + 20_000);
    let now = w.now();
    let status = w.status(cause, None, Some(&record)).await;
    assert_eq!(
        status.blockers,
        vec![
            retained(CopyKind::Backup, "edge", Remaining::Elapsed),
            retained(
                CopyKind::Backup,
                "future",
                Remaining::Until {
                    micros_left: future_end - now
                }
            ),
            retained(CopyKind::Backup, "soon", Remaining::Elapsed),
            retained(CopyKind::Backup, "unknown", Remaining::Unknown),
        ]
    );

    // An end that has not passed, or is not known, cannot be claimed
    // elapsed; the rows and the judgment stay as they were.
    let rows = w.tracker.load(cause).await.unwrap();
    assert_eq!(
        w.gone(
            cause,
            CopyKind::Backup,
            "future",
            GoneEvidence::RetentionElapsed
        )
        .await,
        Err(CopyError::NotElapsed {
            retain_until_micros: future_end,
            now_micros: now
        })
    );
    assert_eq!(
        w.gone(
            cause,
            CopyKind::Backup,
            "unknown",
            GoneEvidence::RetentionElapsed
        )
        .await,
        Err(CopyError::UnknownRetention)
    );
    assert_eq!(
        w.gone(
            cause,
            CopyKind::Backup,
            "missing",
            GoneEvidence::RetentionElapsed
        )
        .await,
        Err(CopyError::NoSuchCopy)
    );
    assert_eq!(
        w.gone(
            cause,
            CopyKind::Provider,
            "soon",
            GoneEvidence::RemovedByOperator
        )
        .await,
        Err(CopyError::NoSuchCopy),
        "a copy of another kind is another copy"
    );
    assert_eq!(
        w.gone(
            cause,
            CopyKind::Backup,
            "bad label",
            GoneEvidence::RemovedByOperator
        )
        .await,
        Err(CopyError::BadLabel)
    );
    assert_eq!(w.tracker.load(cause).await.unwrap(), rows);
    assert_eq!(w.status(cause, None, Some(&record)).await, status);

    // An end that has passed, the end itself included, is accepted.
    for label in ["soon", "edge"] {
        let copy = w
            .gone(
                cause,
                CopyKind::Backup,
                label,
                GoneEvidence::RetentionElapsed,
            )
            .await
            .unwrap();
        assert_eq!(
            copy.gone,
            Some(Gone {
                at_micros: now,
                evidence: GoneEvidence::RetentionElapsed
            })
        );
    }
    assert_eq!(
        w.status(cause, None, Some(&record)).await.blockers,
        vec![
            retained(
                CopyKind::Backup,
                "future",
                Remaining::Until {
                    micros_left: future_end - now
                }
            ),
            retained(CopyKind::Backup, "unknown", Remaining::Unknown),
        ]
    );

    // The operator's own statement needs no end, and the first confirmation
    // of a copy stays.
    for label in ["future", "unknown"] {
        w.gone(
            cause,
            CopyKind::Backup,
            label,
            GoneEvidence::RemovedByOperator,
        )
        .await
        .unwrap();
    }
    let again = w
        .gone(
            cause,
            CopyKind::Backup,
            "soon",
            GoneEvidence::RemovedByOperator,
        )
        .await
        .unwrap();
    assert_eq!(
        again.gone.map(|gone| gone.evidence),
        Some(GoneEvidence::RetentionElapsed)
    );
    assert!(w.status(cause, None, Some(&record)).await.complete());
}

#[tokio::test]
async fn an_inventory_statement_is_refused_while_text_or_files_remain_and_leaves_nothing() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    w.at(T0);
    assert_eq!(
        w.attest(cause, CopyKind::Backup, None).await,
        Err(CopyError::NotRemoved)
    );
    assert_eq!(
        w.attest(cause, CopyKind::Provider, None).await,
        Err(CopyError::NotRemoved)
    );
    assert!(w.tracker.load(cause).await.unwrap().attestations.is_empty());
    let record = w.record().await;
    assert!(w
        .status(cause, None, Some(&record))
        .await
        .blockers
        .contains(&unattested(CopyKind::Backup)));
    assert_eq!(
        attest_inventory(
            w.erasure(None),
            &w.tracker,
            w.topic,
            id(0xbad),
            CopyKind::Backup
        )
        .await,
        Err(CopyError::NoSuchRequest)
    );

    // Text removed, file bytes not: still refused.
    let files = FileCase::new().await;
    let (fw, fcause) = (&files.w, files.cause);
    fw.at(T0);
    fw.remove(None).await;
    assert_eq!(
        fw.attest(fcause, CopyKind::Backup, None).await,
        Err(CopyError::NotRemoved)
    );
    assert!(fw
        .tracker
        .load(fcause)
        .await
        .unwrap()
        .attestations
        .is_empty());

    // Everything removed by reading: accepted at the time of the statement.
    fw.remove(Some(files.blobs.as_ref())).await;
    fw.attest(fcause, CopyKind::Backup, Some(files.blobs.as_ref()))
        .await
        .unwrap();
    let attestations = fw.tracker.load(fcause).await.unwrap().attestations;
    assert_eq!(attestations.len(), 1);
    assert_eq!(attestations[0].kind, CopyKind::Backup);
    assert_eq!(attestations[0].attested_at_micros, fw.now());
}

#[tokio::test]
async fn a_new_copy_ends_the_statement_of_its_kind_only_and_registering_again_does_not() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    let record = w.record().await;
    w.remove(None).await;
    w.at(T0);
    w.attest_both(cause, None).await;
    assert!(w.status(cause, None, Some(&record)).await.complete());

    w.at(T0 + 1_000);
    let first = w
        .register_copy(cause, CopyKind::Provider, "log-1", None)
        .await
        .unwrap();
    assert_eq!(
        w.status(cause, None, Some(&record)).await.blockers,
        vec![
            retained(CopyKind::Provider, "log-1", Remaining::Unknown),
            unattested(CopyKind::Provider)
        ]
    );

    w.at(T0 + 2_000);
    w.attest(cause, CopyKind::Provider, None).await.unwrap();
    assert_eq!(
        w.status(cause, None, Some(&record)).await.blockers,
        vec![retained(CopyKind::Provider, "log-1", Remaining::Unknown)]
    );

    // The same copy stated again is the first row and changes nothing.
    w.at(T0 + 3_000);
    let again = w
        .register_copy(cause, CopyKind::Provider, "log-1", Some(w.now() + HOUR))
        .await
        .unwrap();
    assert_eq!(again, first);
    assert_eq!(
        w.status(cause, None, Some(&record)).await.blockers,
        vec![retained(CopyKind::Provider, "log-1", Remaining::Unknown)]
    );

    // A statement is for one request: another request sees none of it.
    assert!(w.tracker.load(id(0xbad)).await.unwrap().copies.is_empty());
}

#[tokio::test]
async fn an_output_with_no_recorded_provenance_keeps_the_request_incomplete() {
    let case = Case::text_with_untraced_output().await;
    let (w, cause) = (&case.w, case.cause);
    let record = w.record().await;
    w.remove(None).await;
    w.at(T0);
    w.attest_both(cause, None).await;
    let status = w.status(cause, None, Some(&record)).await;
    assert_eq!(status.trace, TraceStatus::Incomplete { untraced: 1 });
    assert_eq!(
        status.blockers,
        vec![Blocker::TraceIncomplete { untraced: 1 }]
    );
    assert!(!status.complete());
}

#[tokio::test]
async fn the_recovery_record_must_hold_the_effect_and_the_ledger_must_reflect_it() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    let material = id(0xA001);
    w.remove(None).await;
    w.at(T0);
    w.attest_both(cause, None).await;

    // The record the request wrote: durable, in its own segment.
    let real = w.record().await;
    let durable = w.status(cause, None, Some(&real)).await;
    let RecordState::Durable { sequence } = durable.record else {
        panic!("the request's own record is durable: {:?}", durable.record);
    };
    // The evidence is the segment that holds the acceptance, written after
    // the segment that holds the intent.
    assert_eq!(sequence, accept_sequence(&real, cause));
    assert!(sequence > real.deletion_positions()[0].sequence);
    assert!(durable.complete());

    // No verified record was given.
    let unchecked = w.status(cause, None, None).await;
    assert_eq!(unchecked.record, RecordState::NotChecked);
    assert_eq!(unchecked.blockers, vec![Blocker::RecordNotDurable]);

    // A record without any deletion effect of the material.
    let empty = MemoryRecoveryRecord::default();
    empty.init(id(0x5002)).await.unwrap();
    let empty = gate(&empty, None).await.unwrap();
    let missing = w.status(cause, None, Some(&empty)).await;
    assert_eq!(missing.record, RecordState::NotInRecord);
    assert_eq!(missing.blockers, vec![Blocker::RecordNotDurable]);

    // An effect of another cause is not the evidence of this request, even
    // when the ledger reflects the request being judged.
    let other = MemoryRecoveryRecord::default();
    other.init(id(0x5003)).await.unwrap();
    other
        .append(&[deletion_effect(w.topic, material, id(0xC0FFEE))])
        .await
        .unwrap();
    let other = gate(&other, None).await.unwrap();
    let other = w.status(cause, None, Some(&other)).await;
    assert_eq!(other.record, RecordState::NotInRecord);
    assert_eq!(other.blockers, vec![Blocker::RecordNotDurable]);

    // An effect that names another topic is not reflected by this ledger.
    let wrong = MemoryRecoveryRecord::default();
    wrong.init(id(0x5004)).await.unwrap();
    wrong
        .append(&[deletion_effect(id(0xbad), material, cause)])
        .await
        .unwrap();
    let wrong = gate(&wrong, None).await.unwrap();
    let status = w.status(cause, None, Some(&wrong)).await;
    assert_eq!(status.record, RecordState::NotReflected);
    assert_eq!(status.blockers, vec![Blocker::RecordNotDurable]);
}

/// A, B: two requests for one material. The ledger holds B's request; the
/// record holds A's intent and A's refusal only.
#[tokio::test]
async fn recovery_evidence_another_requests_refusal_is_not_durability() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    let material = id(0xA001);
    w.remove(None).await;
    w.at(T0);
    w.attest_both(cause, None).await;

    let refused = deletion_effect(w.topic, material, id(0xA11));
    let record = record_of(
        0x5010,
        &[
            vec![refused.clone()],
            vec![RecoveryEffect::rejected_for(&refused)],
        ],
    )
    .await;
    let status = w.status(cause, None, Some(&record)).await;
    assert_eq!(status.record, RecordState::NotInRecord);
    assert_eq!(status.blockers, vec![Blocker::RecordNotDurable]);
}

/// The record holds B's intent and no acceptance (its outcome task was lost).
#[tokio::test]
async fn recovery_evidence_an_intent_without_its_acceptance_is_not_durable() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    let material = id(0xA001);
    w.remove(None).await;
    w.at(T0);
    w.attest_both(cause, None).await;

    let record = record_of(0x5011, &[vec![deletion_effect(w.topic, material, cause)]]).await;
    let status = w.status(cause, None, Some(&record)).await;
    assert_eq!(status.record, RecordState::NotAccepted);
    assert_eq!(status.blockers, vec![Blocker::RecordNotDurable]);
}

/// The record holds B's intent and B's acceptance, after A's refusal: the
/// evidence position is the segment of B's acceptance.
#[tokio::test]
async fn recovery_evidence_the_accept_segment_is_the_evidence_position() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    let material = id(0xA001);
    w.remove(None).await;
    w.at(T0);
    w.attest_both(cause, None).await;

    let refused = deletion_effect(w.topic, material, id(0xA11));
    let intent = deletion_effect(w.topic, material, cause);
    let record = record_of(
        0x5012,
        &[
            vec![refused.clone()],
            vec![RecoveryEffect::rejected_for(&refused)],
            vec![intent.clone()],
            vec![RecoveryEffect::accepted_for(&intent)],
        ],
    )
    .await;
    let intent_segment = record
        .deletion_positions()
        .iter()
        .find(|position| position.cause_event_id == cause)
        .unwrap()
        .sequence;
    let accept_segment = accept_sequence(&record, cause);
    assert_ne!(intent_segment, accept_segment);

    let status = w.status(cause, None, Some(&record)).await;
    assert_eq!(
        status.record,
        RecordState::Durable {
            sequence: accept_segment
        }
    );
    assert!(status.complete());
}

/// A request the ledger holds as a replay wrote it: its own event id is fresh
/// and its causation names `id(0xdead)`, the cause the record's effect carries.
/// Returns the world, the material and the request event.
async fn replayed_request() -> (World, Uuid, Uuid) {
    let w = World::new().await;
    let material = w.register(1, &[]).await;
    let request = w
        .append(
            material,
            DomainEvent::MaterialDeletionRequested(MaterialDeletionRequested {
                schema_version: 1,
                topic_id: w.topic,
                material_id: material,
                material_version: 1,
                requested_by: id(OWNER),
            }),
            Vec::new(),
            1,
        )
        .await;
    (w, material, request)
}

/// The Replayed branch: the request's own event id is not the cause, its
/// causation is. The cause's acceptance (in its own segment) is the evidence;
/// the intent alone is not.
#[tokio::test]
async fn recovery_evidence_a_replayed_request_is_durable_on_its_causes_acceptance() {
    let (w, material, request) = replayed_request().await;
    let cause = id(0xdead);
    assert_ne!(request, cause);
    let intent = deletion_effect(w.topic, material, cause);
    let full = record_of(
        0x5013,
        &[
            vec![intent.clone()],
            vec![RecoveryEffect::accepted_for(&intent)],
        ],
    )
    .await;
    let intent_only = record_of(0x5014, &[vec![intent.clone()]]).await;

    let erased = erase_restored(w.erasure(None), &full.effects())
        .await
        .unwrap();
    assert!(erased.iter().all(RestoredErasure::confirmed));
    w.at(T0);
    w.attest_both(request, None).await;

    let durable = w.status(request, None, Some(&full)).await;
    assert_eq!(
        durable.record,
        RecordState::Durable {
            sequence: accept_sequence(&full, cause)
        }
    );
    assert!(durable.complete(), "{:?}", durable.blockers);

    let unaccepted = w.status(request, None, Some(&intent_only)).await;
    assert_eq!(unaccepted.record, RecordState::NotAccepted);
    assert_eq!(unaccepted.blockers, vec![Blocker::RecordNotDurable]);
}

#[tokio::test]
async fn a_missing_blob_store_a_kept_key_and_unreadable_retention_settings_are_not_removal() {
    let files = FileCase::new().await;
    let (w, cause) = (&files.w, files.cause);
    let record = w.record().await;
    w.at(T0);

    // The text is removed; no blob store is configured.
    w.remove(None).await;
    let no_store = w.status(cause, None, Some(&record)).await;
    assert!(no_store.texts_removed && !no_store.blobs_removed);
    assert!(no_store.blockers.contains(&Blocker::BlobsNotRemoved));

    // A store that answers a delete and still serves the key.
    files
        .blobs
        .noop_delete
        .lock()
        .extend([files.first.key, files.second.key]);
    w.remove(Some(files.blobs.as_ref())).await;
    let kept = w
        .status(cause, Some(files.blobs.as_ref()), Some(&record))
        .await;
    assert!(!kept.blobs_removed);
    assert!(kept.blockers.contains(&Blocker::BlobsNotRemoved));
    files.blobs.noop_delete.lock().clear();

    // The keys are gone but the retention settings cannot be shown.
    files
        .blobs
        .retention_unreadable
        .store(true, Ordering::SeqCst);
    w.remove(Some(files.blobs.as_ref())).await;
    assert!(files.blobs.inner.get(&files.first).await.is_err());
    let unreadable = w
        .status(cause, Some(files.blobs.as_ref()), Some(&record))
        .await;
    assert!(!unreadable.blobs_removed);
    assert!(unreadable.blockers.contains(&Blocker::BlobsNotRemoved));

    // Settings readable again: the blobs no longer block.
    files
        .blobs
        .retention_unreadable
        .store(false, Ordering::SeqCst);
    let readable = w
        .status(cause, Some(files.blobs.as_ref()), Some(&record))
        .await;
    assert!(readable.blobs_removed);
    assert!(!readable.blockers.contains(&Blocker::BlobsNotRemoved));
    w.at(T0 + 1_000);
    w.attest_both(cause, Some(files.blobs.as_ref())).await;
    assert!(w
        .status(cause, Some(files.blobs.as_ref()), Some(&record))
        .await
        .complete());
}

#[tokio::test]
async fn a_key_with_a_version_or_an_unreadable_history_is_not_removal_until_it_is_proven() {
    let files = FileCase::new().await;
    let (w, cause) = (&files.w, files.cause);
    let record = w.record().await;
    w.at(T0);

    // The keys are gone but their history cannot be read to the end.
    files
        .blobs
        .key_history_unreadable
        .store(true, Ordering::SeqCst);
    w.remove(Some(files.blobs.as_ref())).await;
    assert!(files.blobs.inner.get(&files.first).await.is_err());
    assert!(files.blobs.inner.get(&files.second).await.is_err());
    let unreadable = w
        .status(cause, Some(files.blobs.as_ref()), Some(&record))
        .await;
    assert!(!unreadable.blobs_removed);
    assert!(unreadable.blockers.contains(&Blocker::BlobsNotRemoved));
    files
        .blobs
        .key_history_unreadable
        .store(false, Ordering::SeqCst);

    // A version or delete marker is listed under the keys.
    files.blobs.key_retained.store(true, Ordering::SeqCst);
    let versioned = w
        .status(cause, Some(files.blobs.as_ref()), Some(&record))
        .await;
    assert!(!versioned.blobs_removed);
    assert!(versioned.blockers.contains(&Blocker::BlobsNotRemoved));
    files.blobs.key_retained.store(false, Ordering::SeqCst);

    // Proven again: the blobs no longer block and the request completes.
    let proven = w
        .status(cause, Some(files.blobs.as_ref()), Some(&record))
        .await;
    assert!(proven.blobs_removed);
    assert!(!proven.blockers.contains(&Blocker::BlobsNotRemoved));
    w.at(T0 + 1_000);
    w.attest_both(cause, Some(files.blobs.as_ref())).await;
    assert!(w
        .status(cause, Some(files.blobs.as_ref()), Some(&record))
        .await
        .complete());
}

#[tokio::test]
async fn an_upload_reserved_for_the_material_is_not_removal_until_it_expired_and_is_proven_gone() {
    let w = World::new().await;
    let blobs = Arc::new(Faulty::default());
    let first = blobs.put(key(1), payload("revision one")).await.unwrap();
    let late = blobs.put(key(9), payload("late revision")).await.unwrap();
    let m = w.register(1, &[first]).await;
    // An upload for M that no revision commit ever names: it expires one hour
    // after the removal below starts.
    let expires_at_micros = T0 * 1_000 + HOUR;
    w.store
        .reserve_attachment(&AttachmentReservation {
            key: late.key,
            principal_id: id(OWNER),
            topic_id: w.topic,
            state: ReservationState::Reserved,
            reserved_at_micros: 1,
            expires_at_micros,
            target_material_id: Some(m),
        })
        .await
        .unwrap();
    let cause = w.request(0x7001, m).await;
    let record = w.record().await;
    w.at(T0);

    // Everything is deleted and reads as absent, but a write that began under
    // the reservation may still land.
    w.remove(Some(blobs.as_ref())).await;
    assert!(blobs.inner.get(&first).await.is_err());
    assert!(blobs.inner.get(&late).await.is_err());
    let open = w.status(cause, Some(blobs.as_ref()), Some(&record)).await;
    assert!(open.texts_removed);
    assert!(
        !open.blobs_removed,
        "an unexpired upload keeps the request incomplete"
    );
    assert!(open.blockers.contains(&Blocker::BlobsNotRemoved));

    // Expired: no write can follow, but a version under the key still blocks.
    w.at(T0 + HOUR / 1_000);
    blobs.key_retained.store(true, Ordering::SeqCst);
    let retained = w.status(cause, Some(blobs.as_ref()), Some(&record)).await;
    assert!(!retained.blobs_removed);
    assert!(retained.blockers.contains(&Blocker::BlobsNotRemoved));
    blobs.key_retained.store(false, Ordering::SeqCst);

    let ended = w.status(cause, Some(blobs.as_ref()), Some(&record)).await;
    assert!(ended.blobs_removed);
    assert!(!ended.blockers.contains(&Blocker::BlobsNotRemoved));
    w.attest_both(cause, Some(blobs.as_ref())).await;
    assert!(w
        .status(cause, Some(blobs.as_ref()), Some(&record))
        .await
        .complete());
}

fn sha(fill: &str) -> String {
    fill.repeat(32)
}

/// One export on the topic's delivery stream, written as a stored event.
async fn export(
    w: &World,
    number: u64,
    items: Vec<ExportedItem>,
    inputs: Vec<ExportInput>,
) -> Uuid {
    let base = 0xD000 + u128::from(number) * 10;
    w.append(
        delivery_stream_id(w.topic),
        DomainEvent::Delivery(DeliveryEvent::HandoffExported(HandoffExported {
            export: number,
            topic_id: w.topic,
            exported_by: id(OWNER),
            topic_version: 1,
            schema_version: 1,
            bundle_sha256: sha("ab"),
            bundle: reference(base + 1),
            target: reference(base + 2),
            purpose: reference(base + 3),
            items,
            inputs,
        })),
        vec![],
        3 * DAY + 5,
    )
    .await
}

fn official_item() -> Vec<ExportedItem> {
    vec![ExportedItem::OfficialRecord {
        official_version: 1,
        official_event_id: id(0xBEEF),
    }]
}

fn event_input(event_id: Uuid) -> Vec<ExportInput> {
    vec![ExportInput {
        event_id,
        content: None,
    }]
}

fn registration_event(w: &World, material: Uuid) -> Uuid {
    w.store
        .events()
        .into_iter()
        .find(|recorded| {
            recorded.header.stream_id == material
                && matches!(recorded.event, DomainEvent::MaterialRegistered(_))
        })
        .unwrap()
        .header
        .event_id
}

fn concept_event(w: &World, concept: u64, sources: Vec<ConceptSource>) -> DomainEvent {
    DomainEvent::Concept(ConceptEvent::ConceptCreated(ConceptCreated {
        topic_id: w.topic,
        topic_version: 1,
        concept,
        meaning: concept,
        version: 1,
        term: reference(0xC100 + u128::from(concept)),
        text: reference(0xC200 + u128::from(concept)),
        author: id(OWNER),
        sources,
    }))
}

#[tokio::test]
async fn exports_that_already_left_are_shown_and_neither_block_nor_change_anything() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    let m = id(0xA001);
    let u = id(0xA002);
    let record = w.record().await;

    // Export 1 carries an input recorded from M and has a delivery
    // statement; export 2 only from the unrelated material; export 3 an
    // input text on M's removal list; export 4 a concept citing M; export 5
    // a concept that does not.
    let first = export(w, 1, official_item(), event_input(registration_event(w, m))).await;
    w.append(
        delivery_stream_id(w.topic),
        DomainEvent::Delivery(DeliveryEvent::HandoffDeliveryConfirmed(
            HandoffDeliveryConfirmed {
                delivery: 1,
                export: 1,
                export_event_id: first,
                topic_id: w.topic,
                bundle_sha256: sha("ab"),
                confirmed_by: id(OWNER),
                delivered_on_micros: 3 * DAY,
                topic_version: 1,
            },
        )),
        vec![],
        3 * DAY + 10,
    )
    .await;
    export(w, 2, official_item(), event_input(registration_event(w, u))).await;
    export(
        w,
        3,
        official_item(),
        vec![ExportInput {
            event_id: id(0xAAA1),
            // The title of material 1: first version, so on its removal list.
            content: Some(reference(0xA100 + 10 + 1)),
        }],
    )
    .await;
    w.append(
        concept_stream_id(w.topic),
        concept_event(
            w,
            1,
            vec![ConceptSource::Material {
                material_id: m,
                version: 1,
            }],
        ),
        vec![],
        1,
    )
    .await;
    w.append(
        concept_stream_id(w.topic),
        concept_event(w, 2, vec![]),
        vec![],
        1,
    )
    .await;
    export(
        w,
        4,
        vec![ExportedItem::Concept {
            concept: 1,
            meanings: vec![ExportedMeaning {
                meaning: 1,
                version: 1,
            }],
        }],
        event_input(id(0xAAA2)),
    )
    .await;
    export(
        w,
        5,
        vec![ExportedItem::Concept {
            concept: 2,
            meanings: vec![ExportedMeaning {
                meaning: 2,
                version: 1,
            }],
        }],
        event_input(id(0xAAA3)),
    )
    .await;

    w.remove(None).await;
    w.at(T0);
    w.attest_both(cause, None).await;
    let events = w.store.events().len();
    let confirmed = |w: &World| {
        w.store
            .events()
            .iter()
            .filter(|recorded| {
                matches!(
                    recorded.event,
                    DomainEvent::Delivery(DeliveryEvent::HandoffDeliveryConfirmed(_))
                )
            })
            .count()
    };
    let delivery_version = w.version_of(delivery_stream_id(w.topic));
    let delivered = confirmed(w);
    let rows = w.tracker.load(cause).await.unwrap();

    let status = w.status(cause, None, Some(&record)).await;
    assert_eq!(
        status.outside_copies,
        vec![
            OutsideCopy {
                export: 1,
                delivery: Some(1)
            },
            OutsideCopy {
                export: 3,
                delivery: None
            },
            OutsideCopy {
                export: 4,
                delivery: None
            },
        ]
    );
    // The completion does not depend on them, and reading again changes
    // nothing: no delivery event, no delivery number, no tracked row.
    assert!(status.blockers.is_empty() && status.complete());
    assert_eq!(w.status(cause, None, Some(&record)).await, status);
    assert_eq!(w.store.events().len(), events);
    assert_eq!(w.version_of(delivery_stream_id(w.topic)), delivery_version);
    assert_eq!(confirmed(w), delivered);
    assert_eq!(w.tracker.load(cause).await.unwrap(), rows);
}

#[tokio::test]
async fn an_export_of_an_unrelated_material_is_not_marked() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    let record = w.record().await;
    export(
        w,
        1,
        official_item(),
        event_input(registration_event(w, id(0xA002))),
    )
    .await;
    let status = w.status(cause, None, Some(&record)).await;
    assert!(status.outside_copies.is_empty());
}

/// A generated PRD draft written as a stored event, its lineage naming
/// `material` (with the title text `title`) as evidence; returns its event id.
async fn draft(w: &World, version: u64, material: Uuid, title: u128) -> Uuid {
    w.append(
        generated_artifact_stream_id(w.topic),
        DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(DraftGenerated {
            topic_id: w.topic,
            version,
            kind: GeneratedArtifactKind::Prd,
            generated_by: id(OWNER),
            generated_topic_version: 1,
            official_event_id: id(0xD0EE),
            official_version: 1,
            wording_version: 1,
            official_topic_version: 1,
            body: reference(0xD000 + u128::from(version)),
            lineage: vec![LineageEntry {
                section: DraftSection::PremisesAndEvidence,
                source: LineageSource::Evidence,
                event_id: id(0xD0FF),
                content: Some(reference(title)),
                source_id: Some(material),
                related_id: None,
                version: Some(1),
                state: None,
                member: None,
                statement: None,
            }],
        })),
        vec![],
        3 * DAY + 1,
    )
    .await
}

#[tokio::test]
async fn stored_derivative_an_export_of_a_draft_that_names_the_material_is_an_outside_copy() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    let record = w.record().await;
    // Draft 1 names M as its evidence, draft 2 the unrelated material; each
    // is exported alone, and no export input comes from M.
    let affected = draft(w, 1, id(0xA001), 0xA100 + 10 + 1).await;
    let unrelated = draft(w, 2, id(0xA002), 0xA100 + 20 + 1).await;
    let item = |version: u64, draft_event_id: Uuid| {
        vec![ExportedItem::ArtifactDraft {
            kind: GeneratedArtifactKind::Prd,
            version,
            draft_event_id,
        }]
    };
    export(w, 1, item(1, affected), event_input(id(0xAAA1))).await;
    export(w, 2, item(2, unrelated), event_input(id(0xAAA2))).await;
    let status = w.status(cause, None, Some(&record)).await;
    assert_eq!(
        status.outside_copies,
        vec![OutsideCopy {
            export: 1,
            delivery: None
        }],
        "only the export of the draft that names M is an outside copy"
    );
}

#[tokio::test]
async fn a_label_outside_the_allowed_set_is_refused_and_leaves_no_row() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    let too_long = "x".repeat(81);
    for label in ["", too_long.as_str(), "has space", "a/b", "한글"] {
        assert_eq!(
            w.register_copy(cause, CopyKind::Backup, label, None).await,
            Err(CopyError::BadLabel),
            "register {label:?}"
        );
        assert_eq!(
            w.gone(
                cause,
                CopyKind::Backup,
                label,
                GoneEvidence::RemovedByOperator
            )
            .await,
            Err(CopyError::BadLabel),
            "gone {label:?}"
        );
    }
    let rows = w.tracker.load(cause).await.unwrap();
    assert!(rows.copies.is_empty() && rows.attestations.is_empty());
}

#[tokio::test]
async fn confirming_a_copy_that_is_already_gone_returns_it_unchanged() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    w.at(T0);
    let end = w.now() + HOUR;
    w.register_copy(cause, CopyKind::Backup, "nightly-1", Some(end))
        .await
        .unwrap();
    let first = w
        .gone(
            cause,
            CopyKind::Backup,
            "nightly-1",
            GoneEvidence::RemovedByOperator,
        )
        .await
        .unwrap();
    assert!(first.gone.is_some());
    let rows = w.tracker.load(cause).await.unwrap();

    // The end is still ahead, yet the repeated statement is a no-op rather
    // than a refusal, and it keeps the first evidence and time.
    w.at(T0 + 1_000);
    let again = w
        .gone(
            cause,
            CopyKind::Backup,
            "nightly-1",
            GoneEvidence::RetentionElapsed,
        )
        .await;
    assert_eq!(again, Ok(first));
    assert_eq!(w.tracker.load(cause).await.unwrap(), rows);
}

#[tokio::test]
async fn ensure_request_finds_the_request_and_refuses_an_unknown_id() {
    let case = Case::text().await;
    let (w, cause) = (&case.w, case.cause);
    assert_eq!(
        ensure_request(&w.erasure(None), w.topic, cause).await,
        Ok(())
    );
    assert_eq!(
        ensure_request(&w.erasure(None), w.topic, id(0xDEAD_BEEF)).await,
        Err(CopyError::NoSuchRequest)
    );
}

#[tokio::test]
async fn assessing_an_unknown_request_is_no_such_request() {
    let case = Case::text().await;
    let w = &case.w;
    let assessed = assess(w.erasure(None), &w.tracker, None, w.topic, id(0xDEAD_BEEF)).await;
    assert!(matches!(assessed, Err(AssessError::NoSuchRequest)));
}
