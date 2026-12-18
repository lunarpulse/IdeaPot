// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What the requester of a deletion reads and can repeat (8.9): the stage and
//! the closed reasons are derived on every read, only the people who may ask
//! get an answer, and a check repeats the removal and reads the same judgment.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use ideapot_application::recovery_erasure::RestoredErasurePorts;
use ideapot_application::recovery_replay::ReplayPorts;
use ideapot_application::services::sharing_policy::{
    designate_sharing_admin, SharingPolicyCommandPorts,
};
use ideapot_application::testkit::{
    blob_memory::MemoryBlobStore,
    commit_memory::MemoryCommitPort,
    connector_stub::seed_connector_material,
    determinism_fakes::{FakeClock, FakeId},
    extraction_stub::StubExtractionPort,
    panic_adapters::PanicId,
    recovery_memory::MemoryRecoveryRecord,
    retention_memory::MemoryRetention,
};
use ideapot_application::*;
use ideapot_domain::recovery::{RecordHead, RecoveryEffect, Segment};
use ideapot_kernel::blob::{BlobKey, BlobRef};
use ideapot_wire::workbench::*;

use deletion_common::contents::reference;
use deletion_common::ids::id;
use deletion_common::people::person;

mod deletion_common {
    pub mod contents;
    pub mod ids;
    pub mod people;
}

const OWNER: u128 = 1;
const MEMBER: u128 = 2;
const ADMIN: u128 = 3;
const READER: u128 = 4;
const ELSEWHERE: u128 = 5;

/// A content store whose removal can be made to fail and that counts calls.
struct Faulty {
    inner: Arc<MemoryCommitPort>,
    fail: AtomicBool,
    calls: AtomicUsize,
}

impl Faulty {
    fn new(inner: Arc<MemoryCommitPort>, fail: bool) -> Self {
        Self {
            inner,
            fail: AtomicBool::new(fail),
            calls: AtomicUsize::new(0),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl ContentStorePort for Faulty {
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
impl ContentEraserPort for Faulty {
    async fn erase(
        &self,
        cause_event_id: Uuid,
        references: &[ContentRef],
    ) -> Result<(), PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail.load(Ordering::SeqCst) {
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

struct World {
    store: Arc<MemoryCommitPort>,
    recorder: Arc<MemoryRecoveryRecord>,
    tracker: MemoryRetention,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    fixture: AtomicU64,
}

/// A blob store that can leave a deleted key readable.
struct FaultyBlobs {
    inner: MemoryBlobStore,
    keep: AtomicBool,
}

#[async_trait]
impl BlobStorePort for FaultyBlobs {
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        self.inner.put(key, bytes).await
    }
    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        self.inner.get(reference).await
    }
    async fn delete(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        if self.keep.load(Ordering::SeqCst) {
            return Ok(());
        }
        self.inner.delete(key).await
    }
}

#[async_trait]
impl BlobEraserPort for FaultyBlobs {
    async fn confirm_key_unretained(&self, _key: &BlobKey) -> Result<(), BlobStoreError> {
        Ok(())
    }

    async fn confirm_unretained(&self) -> Result<(), BlobStoreError> {
        Ok(())
    }
}

/// A recovery record that counts how often it is read.
struct CountingRecord {
    inner: Arc<MemoryRecoveryRecord>,
    reads: AtomicUsize,
}

#[async_trait]
impl RecoveryRecordPort for CountingRecord {
    async fn init(&self, installation_id: Uuid) -> Result<RecordHead, RecoveryRecordError> {
        self.inner.init(installation_id).await
    }
    async fn append(&self, effects: &[RecoveryEffect]) -> Result<RecordHead, RecoveryRecordError> {
        self.inner.append(effects).await
    }
    async fn head(&self) -> Result<Option<RecordHead>, RecoveryRecordError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.head().await
    }
    async fn read_all(&self) -> Result<Vec<Segment>, RecoveryRecordError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.read_all().await
    }
}

impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let recorder = Arc::new(MemoryRecoveryRecord::default());
        recorder.init(id(0x5001)).await.unwrap();
        let ids = FakeId::new(1, 1);
        let clock = Arc::new(FakeClock::new(1_000));
        let topic = Self::open(&store, &ids, clock.as_ref(), OWNER, "Topic").await;
        let world = Self {
            store,
            recorder,
            tracker: MemoryRetention::new(),
            ids,
            clock,
            topic,
            fixture: AtomicU64::new(0),
        };
        for member in [MEMBER, ADMIN, READER] {
            world
                .membership(world.topic, member, MembershipAction::Admit)
                .await;
        }
        world
    }

    async fn open(
        store: &Arc<MemoryCommitPort>,
        ids: &FakeId,
        clock: &FakeClock,
        by: u128,
        title: &str,
    ) -> Uuid {
        handle_open_topic(
            store.as_ref(),
            ids,
            clock,
            &person(by),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: title.into(),
                purpose: "Purpose".into(),
            },
        )
        .await
        .unwrap()
        .topic_id
    }

    async fn membership(&self, topic: Uuid, member: u128, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &person(OWNER),
            MembershipRequest {
                command_id: self.ids.next_uuid(),
                topic_id: topic,
                member_id: id(member),
                action,
            },
        )
        .await
        .unwrap();
    }

    async fn designate(&self, account: u128) {
        designate_sharing_admin(
            SharingPolicyCommandPorts {
                commit: self.store.as_ref(),
                ledger: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &person(OWNER),
            id(account),
            true,
            self.ids.next_uuid(),
        )
        .await
        .unwrap();
    }

    async fn send(
        &self,
        who: u128,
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
                clock: self.clock.as_ref(),
            },
            &person(who),
            WorkbenchCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                action,
            },
        )
        .await
    }

    async fn register(&self, who: u128) -> Uuid {
        self.send(
            who,
            WorkbenchActionWire::RegisterMaterial {
                filename: "memo.md".into(),
                title: "Memo title".into(),
                body: "# Memo\nA secret body".into(),
                audience: "Topic members".into(),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                attachment: None,
                interpretation: None,
                position: None,
                offline: None,
            },
        )
        .await
        .unwrap()
        .target_id
    }

    async fn request(&self, who: u128, material: Uuid) {
        self.send(
            who,
            WorkbenchActionWire::RequestMaterialDeletion {
                material_id: material,
            },
        )
        .await
        .expect("the request is accepted");
    }

    fn request_event(&self, material: Uuid) -> Uuid {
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

    fn service(&self) -> TopicWorkbenchService {
        TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    fn ports<'a>(
        &'a self,
        text: &'a dyn ContentEraserPort,
        record: Option<&'a dyn RecoveryRecordPort>,
    ) -> DeletionProgressPorts<'a> {
        self.ports_with(text, None, record)
    }

    fn ports_with<'a>(
        &'a self,
        text: &'a dyn ContentEraserPort,
        blobs: Option<&'a dyn BlobEraserPort>,
        record: Option<&'a dyn RecoveryRecordPort>,
    ) -> DeletionProgressPorts<'a> {
        DeletionProgressPorts {
            erasure: RestoredErasurePorts {
                replay: ReplayPorts {
                    commit: self.store.as_ref(),
                    ledger: self.store.as_ref(),
                    approvals: self.store.as_ref(),
                    ids: &PanicId,
                    clock: self.clock.as_ref(),
                },
                workbench: self.store.as_ref(),
                sessions: self.store.as_ref(),
                text,
                blobs,
            },
            tracker: &self.tracker,
            record,
        }
    }

    async fn read(
        &self,
        who: u128,
        topic: Uuid,
        material: Uuid,
        eraser: &Faulty,
        record: bool,
    ) -> Result<DeletionProgressWire, WorkbenchError> {
        self.read_with(who, topic, material, eraser, None, record)
            .await
    }

    async fn read_with(
        &self,
        who: u128,
        topic: Uuid,
        material: Uuid,
        eraser: &Faulty,
        blobs: Option<&dyn BlobEraserPort>,
        record: bool,
    ) -> Result<DeletionProgressWire, WorkbenchError> {
        let record = record.then_some(self.recorder.as_ref() as &dyn RecoveryRecordPort);
        read_progress(
            &self.service(),
            self.ports_with(eraser, blobs, record),
            id(who),
            topic,
            material,
        )
        .await
    }

    async fn retry(
        &self,
        who: u128,
        topic: Uuid,
        material: Uuid,
        eraser: &Faulty,
        record: bool,
    ) -> Result<DeletionProgressWire, WorkbenchError> {
        self.retry_with(who, topic, material, eraser, None, record)
            .await
    }

    async fn retry_with(
        &self,
        who: u128,
        topic: Uuid,
        material: Uuid,
        eraser: &Faulty,
        blobs: Option<&dyn BlobEraserPort>,
        record: bool,
    ) -> Result<DeletionProgressWire, WorkbenchError> {
        let record = record.then_some(self.recorder.as_ref() as &dyn RecoveryRecordPort);
        retry_removal(
            &self.service(),
            self.ports_with(eraser, blobs, record),
            id(who),
            topic,
            material,
        )
        .await
    }

    /// Appends one fixture event to `stream` at its current version and
    /// returns its event id.
    async fn append(&self, stream: Uuid, event: DomainEvent, writes: Vec<ContentWrite>) -> Uuid {
        let n = u128::from(self.fixture.fetch_add(1, Ordering::SeqCst));
        let event_id = id(0xE000_0000 + n);
        let version = self
            .store
            .events()
            .iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .count() as u64;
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
        event_id
    }

    /// A file material of `MEMBER` whose only version is `blob`.
    async fn register_file(&self, number: u128, blob: BlobRef) -> Uuid {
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
                registered_by: id(MEMBER),
                attachment: Some(MaterialAttachment {
                    channel: InputChannel::Pdf,
                    blob,
                    media_type: PDF_MEDIA_TYPE.into(),
                    extraction: ExtractionState::Extracted,
                    extraction_issue: None,
                }),
                offline: None,
                connector: None,
            }),
            vec![
                ContentWrite {
                    reference: reference(base + 1),
                    body: format!("File title {number}"),
                },
                ContentWrite {
                    reference: reference(base + 2),
                    body: format!("File text {number}"),
                },
            ],
        )
        .await;
        material
    }

    fn registration_event(&self, material: Uuid) -> Uuid {
        self.store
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

    /// An export already made whose recorded input is `event_id`.
    async fn export_of(&self, number: u64, event_id: Uuid) {
        let base = 0xD000 + u128::from(number) * 10;
        self.append(
            delivery_stream_id(self.topic),
            DomainEvent::Delivery(DeliveryEvent::HandoffExported(HandoffExported {
                export: number,
                topic_id: self.topic,
                exported_by: id(OWNER),
                topic_version: 1,
                schema_version: 1,
                bundle_sha256: "ab".repeat(32),
                bundle: reference(base + 1),
                target: reference(base + 2),
                purpose: reference(base + 3),
                items: vec![ExportedItem::OfficialRecord {
                    official_version: 1,
                    official_event_id: id(0xBEEF),
                }],
                inputs: vec![ExportInput {
                    event_id,
                    content: None,
                }],
            })),
            vec![],
        )
        .await;
    }

    fn version_of(&self, stream: Uuid) -> u64 {
        self.store
            .events()
            .iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .count() as u64
    }

    async fn attest_both(&self, eraser: &Faulty, material: Uuid) {
        for kind in CopyKind::ALL {
            attest_inventory(
                self.ports(eraser, None).erasure,
                &self.tracker,
                self.topic,
                self.request_event(material),
                kind,
            )
            .await
            .unwrap();
        }
    }
}

fn reasons(progress: &DeletionProgressWire) -> Vec<DeletionReasonWire> {
    progress.reasons.clone()
}

#[tokio::test]
async fn the_stage_follows_the_removal_and_is_the_same_after_a_reload() {
    let w = World::new().await;
    let eraser = Faulty::new(w.store.clone(), false);
    let material = w.register(MEMBER).await;
    w.request(MEMBER, material).await;

    // Requested, nothing removed yet: removing.
    let before = w
        .read(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    assert_eq!(before.stage, DeletionStageWire::Removing);
    assert_eq!(
        reasons(&before),
        vec![
            DeletionReasonWire::TextsNotRemoved,
            DeletionReasonWire::InventoryUnattested
        ]
    );
    assert_eq!(eraser.calls(), 0, "reading removes nothing");

    // Checking again removes the text; nobody stated the copy lists, so the
    // deletion is not confirmed.
    let after = w
        .retry(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    assert_eq!(after.stage, DeletionStageWire::Remaining);
    assert_eq!(
        reasons(&after),
        vec![DeletionReasonWire::InventoryUnattested]
    );
    let reloaded = w
        .read(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    assert_eq!(reloaded, after);
    // A second check, as from a second tab, reaches the same state.
    let again = w
        .retry(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    assert_eq!(again, after);

    // Only after the operator's statements is it confirmed.
    w.attest_both(&eraser, material).await;
    let done = w
        .read(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    assert_eq!(done.stage, DeletionStageWire::Confirmed);
    assert!(done.reasons.is_empty());
}

#[tokio::test]
async fn a_failing_store_stays_removing_until_it_recovers() {
    let w = World::new().await;
    let eraser = Faulty::new(w.store.clone(), true);
    let material = w.register(MEMBER).await;
    w.request(MEMBER, material).await;

    let failed = w
        .retry(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    assert_eq!(failed.stage, DeletionStageWire::Removing);
    assert!(failed
        .reasons
        .contains(&DeletionReasonWire::TextsNotRemoved));
    assert!(eraser.calls() > 0, "the removal was attempted");
    let still = w
        .retry(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    assert_eq!(still, failed);

    eraser.fail.store(false, Ordering::SeqCst);
    let recovered = w
        .retry(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    assert_eq!(recovered.stage, DeletionStageWire::Remaining);
    assert!(!recovered
        .reasons
        .contains(&DeletionReasonWire::TextsNotRemoved));
}

#[tokio::test]
async fn a_missing_recovery_record_and_a_retained_copy_are_closed_reasons() {
    let w = World::new().await;
    let eraser = Faulty::new(w.store.clone(), false);
    let material = w.register(MEMBER).await;
    w.request(MEMBER, material).await;
    w.retry(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    w.attest_both(&eraser, material).await;

    // Without a recovery record nothing is durable, whatever else holds.
    let unrecorded = w
        .read(MEMBER, w.topic, material, &eraser, false)
        .await
        .unwrap();
    assert_eq!(unrecorded.stage, DeletionStageWire::Remaining);
    assert_eq!(
        reasons(&unrecorded),
        vec![DeletionReasonWire::RecordNotDurable]
    );

    // A registered backup keeps it open; the label never reaches the answer.
    register_copy(
        &w.tracker,
        w.clock.as_ref(),
        w.request_event(material),
        CopyKind::Backup,
        "nightly-secret-label",
        None,
    )
    .await
    .unwrap();
    let retained = w
        .read(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    assert_eq!(retained.stage, DeletionStageWire::Remaining);
    assert_eq!(
        reasons(&retained),
        vec![
            DeletionReasonWire::CopyRetained,
            DeletionReasonWire::InventoryUnattested
        ]
    );
    let text = serde_json::to_string(&retained).unwrap();
    for leaked in ["nightly", "secret", "Memo", "backup"] {
        assert!(!text.contains(leaked), "{text}");
    }
    let keys: Vec<String> = serde_json::to_value(&retained)
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    let mut keys = keys;
    keys.sort();
    assert_eq!(
        keys,
        [
            "material_id",
            "outside_copy",
            "reasons",
            "remote_original",
            "stage"
        ]
    );
}

#[tokio::test]
async fn only_the_people_who_may_ask_get_an_answer_and_nobody_else_removes_anything() {
    let w = World::new().await;
    let eraser = Faulty::new(w.store.clone(), false);
    w.designate(ADMIN).await;
    let material = w.register(MEMBER).await;
    let unrequested = w.register(MEMBER).await;
    w.request(MEMBER, material).await;
    // The other topic's creator is a person who is not in this topic.
    let elsewhere = World::open(&w.store, &w.ids, w.clock.as_ref(), ELSEWHERE, "Elsewhere").await;
    let events = w.store.events().len();
    let effects = w.recorder.appended_effects().len();

    // A reader, the topic's creator (neither registrant nor administrator), a
    // person who is not in the topic and the other topic's creator.
    for who in [READER, OWNER, ELSEWHERE, 99] {
        assert_eq!(
            w.read(who, w.topic, material, &eraser, true).await,
            Err(WorkbenchError::NotFound),
            "read by {who}"
        );
        assert_eq!(
            w.retry(who, w.topic, material, &eraser, true).await,
            Err(WorkbenchError::NotFound),
            "check by {who}"
        );
    }
    // The right person with the wrong topic, a material that was never
    // requested and an id that is nobody's.
    assert_eq!(
        w.read(MEMBER, elsewhere, material, &eraser, true).await,
        Err(WorkbenchError::NotFound)
    );
    for target in [unrequested, id(0xDEAD)] {
        assert_eq!(
            w.read(MEMBER, w.topic, target, &eraser, true).await,
            Err(WorkbenchError::NotFound)
        );
        assert_eq!(
            w.retry(MEMBER, w.topic, target, &eraser, true).await,
            Err(WorkbenchError::NotFound)
        );
    }
    assert_eq!(eraser.calls(), 0, "no refusal removed anything");
    assert_eq!(w.store.events().len(), events);
    assert_eq!(w.recorder.appended_effects().len(), effects);

    // The topic's named administrator may ask; a member removed from the
    // topic no longer may.
    assert!(w
        .read(ADMIN, w.topic, material, &eraser, true)
        .await
        .is_ok());
    assert!(w
        .read(MEMBER, w.topic, material, &eraser, true)
        .await
        .is_ok());
    w.membership(w.topic, MEMBER, MembershipAction::Remove)
        .await;
    assert_eq!(
        w.read(MEMBER, w.topic, material, &eraser, true).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        w.retry(MEMBER, w.topic, material, &eraser, true).await,
        Err(WorkbenchError::NotFound)
    );
}

#[tokio::test]
async fn a_connector_material_says_the_remote_original_stays_and_a_local_one_does_not() {
    let w = World::new().await;
    let eraser = Faulty::new(w.store.clone(), false);
    let remote = id(0xC0);
    seed_connector_material(
        w.store.as_ref(),
        w.store.as_ref(),
        w.topic,
        remote,
        id(MEMBER),
        "Design doc",
        "Stored design text",
    )
    .await;
    let local = w.register(MEMBER).await;
    w.request(MEMBER, remote).await;
    w.request(MEMBER, local).await;

    let read = w
        .read(MEMBER, w.topic, remote, &eraser, true)
        .await
        .unwrap();
    assert!(read.remote_original);
    assert!(
        !w.read(MEMBER, w.topic, local, &eraser, true)
            .await
            .unwrap()
            .remote_original
    );
    // The flag is the registration's, so a removal does not change it.
    let retried = w
        .retry(MEMBER, w.topic, remote, &eraser, true)
        .await
        .unwrap();
    assert!(retried.remote_original);
}

#[tokio::test]
async fn an_export_of_the_material_is_marked_without_changing_the_stage_or_writing_anything() {
    let w = World::new().await;
    let eraser = Faulty::new(w.store.clone(), false);
    let material = w.register(MEMBER).await;
    let unrelated = w.register(MEMBER).await;
    w.request(MEMBER, material).await;
    let before = w
        .read(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    assert!(!before.outside_copy);

    w.export_of(1, w.registration_event(material)).await;
    let events = w.store.events().len();
    let delivery = w.version_of(delivery_stream_id(w.topic));
    let after = w
        .read(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    assert!(after.outside_copy);
    assert_eq!(
        (after.stage, &after.reasons),
        (before.stage, &before.reasons)
    );
    assert_eq!(w.store.events().len(), events, "reading wrote nothing");
    assert_eq!(w.version_of(delivery_stream_id(w.topic)), delivery);

    // Checking again removes the text and still writes no event; the mark
    // stays and the deletion is not held open by it.
    let retried = w
        .retry(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    assert!(retried.outside_copy);
    assert_eq!(retried.stage, DeletionStageWire::Remaining);
    assert_eq!(w.store.events().len(), events);
    assert_eq!(w.version_of(delivery_stream_id(w.topic)), delivery);

    // An export of another material is not this material's mark.
    w.request(MEMBER, unrelated).await;
    assert!(
        !w.read(MEMBER, w.topic, unrelated, &eraser, true)
            .await
            .unwrap()
            .outside_copy
    );
}

#[tokio::test]
async fn a_file_is_removing_until_its_blob_is_removed_and_a_failing_blob_store_keeps_it_so() {
    let w = World::new().await;
    let eraser = Faulty::new(w.store.clone(), false);
    let blobs = FaultyBlobs {
        inner: MemoryBlobStore::new(),
        keep: AtomicBool::new(false),
    };
    let key = BlobKey(id(0xB001));
    let blob = blobs
        .put(key, b"%PDF-1.4\n% file\n%%EOF\n".to_vec())
        .await
        .unwrap();
    let material = w.register_file(1, blob).await;
    w.request(MEMBER, material).await;

    let before = w
        .read_with(MEMBER, w.topic, material, &eraser, Some(&blobs), true)
        .await
        .unwrap();
    assert_eq!(before.stage, DeletionStageWire::Removing);
    assert!(before
        .reasons
        .contains(&DeletionReasonWire::BlobsNotRemoved));

    // No blob store at all: the text goes, the file cannot be confirmed.
    let without = w
        .retry_with(MEMBER, w.topic, material, &eraser, None, true)
        .await
        .unwrap();
    assert_eq!(without.stage, DeletionStageWire::Removing);
    assert_eq!(
        reasons(&without),
        vec![
            DeletionReasonWire::BlobsNotRemoved,
            DeletionReasonWire::InventoryUnattested
        ]
    );
    assert!(
        blobs.inner.get(&blob).await.is_ok(),
        "nothing removed the bytes"
    );

    // A store that keeps the key leaves it removing.
    blobs.keep.store(true, Ordering::SeqCst);
    let failed = w
        .retry_with(MEMBER, w.topic, material, &eraser, Some(&blobs), true)
        .await
        .unwrap();
    assert_eq!(failed.stage, DeletionStageWire::Removing);
    assert!(failed
        .reasons
        .contains(&DeletionReasonWire::BlobsNotRemoved));

    blobs.keep.store(false, Ordering::SeqCst);
    let after = w
        .retry_with(MEMBER, w.topic, material, &eraser, Some(&blobs), true)
        .await
        .unwrap();
    assert_eq!(after.stage, DeletionStageWire::Remaining);
    assert_eq!(
        reasons(&after),
        vec![DeletionReasonWire::InventoryUnattested]
    );
    assert!(blobs.inner.get(&blob).await.is_err(), "the bytes are gone");
}

#[tokio::test]
async fn the_remove_only_function_removes_without_reading_the_record_and_keeps_the_gate() {
    let w = World::new().await;
    let eraser = Faulty::new(w.store.clone(), false);
    let material = w.register(MEMBER).await;
    w.request(MEMBER, material).await;
    let record = CountingRecord {
        inner: w.recorder.clone(),
        reads: AtomicUsize::new(0),
    };

    remove_requested(
        &w.service(),
        w.ports(&eraser, Some(&record)),
        id(MEMBER),
        w.topic,
        material,
    )
    .await
    .unwrap();
    assert!(eraser.calls() > 0, "the removal ran");
    assert_eq!(
        record.reads.load(Ordering::SeqCst),
        0,
        "no judgment was read"
    );
    let read = w
        .read(MEMBER, w.topic, material, &eraser, true)
        .await
        .unwrap();
    assert_eq!(read.stage, DeletionStageWire::Remaining);
    assert_eq!(
        reasons(&read),
        vec![DeletionReasonWire::InventoryUnattested]
    );

    // The same gate as the read: nobody else removes anything.
    let calls = eraser.calls();
    for who in [READER, OWNER, 99] {
        assert_eq!(
            remove_requested(
                &w.service(),
                w.ports(&eraser, Some(&record)),
                id(who),
                w.topic,
                material,
            )
            .await,
            Err(WorkbenchError::NotFound),
            "removal by {who}"
        );
    }
    assert_eq!(eraser.calls(), calls);
    assert_eq!(record.reads.load(Ordering::SeqCst), 0);
}

/// 8.17: the requester's removal names the uploads reserved for the material
/// even when the material has no file original in the ledger, and an upload of
/// another person, another material or no material is left alone.
#[tokio::test]
async fn the_removal_deletes_an_upload_reserved_for_the_material_and_only_that_one() {
    let w = World::new().await;
    let eraser = Faulty::new(w.store.clone(), false);
    let blobs = FaultyBlobs {
        inner: MemoryBlobStore::new(),
        keep: AtomicBool::new(false),
    };
    let material = w.register(MEMBER).await;
    let other = w.register(MEMBER).await;
    let reserve = |number: u128, who: u128, target: Option<Uuid>| {
        let key = BlobKey(id(0xB800 + number));
        let reservation = AttachmentReservation {
            key,
            principal_id: id(who),
            topic_id: w.topic,
            state: ReservationState::Reserved,
            reserved_at_micros: 1_000_000,
            expires_at_micros: 5_000_000,
            target_material_id: target,
        };
        (key, reservation)
    };
    let bytes = b"%PDF-1.4\n% upload\n%%EOF\n".to_vec();
    let (mine, mine_reservation) = reserve(1, MEMBER, Some(material));
    let (untargeted, untargeted_reservation) = reserve(2, MEMBER, None);
    let (elsewhere, elsewhere_reservation) = reserve(3, MEMBER, Some(other));
    let (foreign, foreign_reservation) = reserve(4, READER, Some(material));
    let mut held = Vec::new();
    for (key, reservation) in [
        (mine, mine_reservation),
        (untargeted, untargeted_reservation),
        (elsewhere, elsewhere_reservation),
        (foreign, foreign_reservation),
    ] {
        w.store.reserve_attachment(&reservation).await.unwrap();
        held.push(blobs.put(key, bytes.clone()).await.unwrap());
    }
    w.request(MEMBER, material).await;

    let during = w
        .retry_with(MEMBER, w.topic, material, &eraser, Some(&blobs), true)
        .await
        .unwrap();
    assert_eq!(during.stage, DeletionStageWire::Removing);
    assert!(
        during
            .reasons
            .contains(&DeletionReasonWire::BlobsNotRemoved),
        "an upload that may still be written is not removed yet"
    );
    assert!(
        blobs.inner.get(&held[0]).await.is_err(),
        "the upload reserved for the material was deleted at once"
    );
    for kept in &held[1..] {
        assert!(blobs.inner.get(kept).await.is_ok(), "{}", kept.key);
    }

    w.clock.set_time(6_000);
    let after = w
        .retry_with(MEMBER, w.topic, material, &eraser, Some(&blobs), true)
        .await
        .unwrap();
    assert_eq!(after.stage, DeletionStageWire::Remaining);
    assert_eq!(
        reasons(&after),
        vec![DeletionReasonWire::InventoryUnattested],
        "only the registrant's upload for this material held the request up"
    );
    for kept in &held[1..] {
        assert!(blobs.inner.get(kept).await.is_ok(), "{}", kept.key);
    }
}

/// What the revoking tracker takes away from someone during the judgment.
#[derive(Clone, Copy)]
enum Revoke {
    Membership(u128),
    Admin(u128),
}

/// A retention tracker that delegates to the world's real one; its first
/// `load` (the judgment's read) first takes an entitlement away.
struct RevokingTracker {
    world: Arc<World>,
    revoke: std::sync::Mutex<Option<Revoke>>,
}

impl RevokingTracker {
    fn new(world: &Arc<World>, revoke: Option<Revoke>) -> Self {
        Self {
            world: world.clone(),
            revoke: std::sync::Mutex::new(revoke),
        }
    }

    /// Whether no revocation is waiting: it ran during a `load`.
    fn spent(&self) -> bool {
        self.revoke.lock().unwrap().is_none()
    }
}

#[async_trait]
impl RetentionTrackerPort for RevokingTracker {
    async fn register(&self, copy: &RetainedCopy) -> Result<RetainedCopy, PortError> {
        self.world.tracker.register(copy).await
    }
    async fn mark_gone(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        label: &str,
        at_micros: i64,
        evidence: GoneEvidence,
    ) -> Result<Option<RetainedCopy>, PortError> {
        self.world
            .tracker
            .mark_gone(request_event_id, kind, label, at_micros, evidence)
            .await
    }
    async fn attest(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        at_micros: i64,
    ) -> Result<(), PortError> {
        self.world
            .tracker
            .attest(request_event_id, kind, at_micros)
            .await
    }
    async fn load(&self, request_event_id: Uuid) -> Result<RetentionRecords, PortError> {
        let revoke = self.revoke.lock().unwrap().take();
        match revoke {
            Some(Revoke::Membership(who)) => {
                self.world
                    .membership(self.world.topic, who, MembershipAction::Remove)
                    .await;
            }
            Some(Revoke::Admin(who)) => self.world.revoke(who).await,
            None => {}
        }
        self.world.tracker.load(request_event_id).await
    }
    async fn blob_store_binding(&self) -> Result<Option<Uuid>, PortError> {
        self.world.tracker.blob_store_binding().await
    }
    async fn bind_blob_store(&self, store_id: Uuid) -> Result<Uuid, PortError> {
        self.world.tracker.bind_blob_store(store_id).await
    }
}

impl World {
    /// Takes the sharing-administrator grant of `account` away.
    async fn revoke(&self, account: u128) {
        designate_sharing_admin(
            SharingPolicyCommandPorts {
                commit: self.store.as_ref(),
                ledger: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &person(OWNER),
            id(account),
            false,
            self.ids.next_uuid(),
        )
        .await
        .unwrap();
    }
}

/// A world with `ADMIN` designated and a material of `MEMBER` whose deletion
/// `MEMBER` requested.
async fn requested_world() -> (Arc<World>, Uuid) {
    let world = World::new().await;
    world.designate(ADMIN).await;
    let material = world.register(MEMBER).await;
    world.request(MEMBER, material).await;
    (Arc::new(world), material)
}

/// `read_progress` (or `retry_removal`) by `who` on a failing store, with
/// `revoke` taking effect during the judgment's retention read.
async fn judged(
    world: &Arc<World>,
    revoke: Option<Revoke>,
    who: u128,
    material: Uuid,
    retry: bool,
) -> Result<DeletionProgressWire, WorkbenchError> {
    let eraser = Faulty::new(world.store.clone(), true);
    let tracker = RevokingTracker::new(world, revoke);
    let record = Some(world.recorder.as_ref() as &dyn RecoveryRecordPort);
    let ports = DeletionProgressPorts {
        tracker: &tracker,
        ..world.ports(&eraser, record)
    };
    let answer = if retry {
        retry_removal(&world.service(), ports, id(who), world.topic, material).await
    } else {
        read_progress(&world.service(), ports, id(who), world.topic, material).await
    };
    assert!(
        tracker.spent(),
        "the revocation ran while the judgment was read"
    );
    answer
}

async fn registrants_membership_removed_during_the_judgment(retry: bool) {
    let (w, material) = requested_world().await;
    assert_eq!(
        judged(
            &w,
            Some(Revoke::Membership(MEMBER)),
            MEMBER,
            material,
            retry
        )
        .await,
        Err(WorkbenchError::NotFound),
        "the registrant lost the membership while the judgment was read"
    );

    // The administrator stays entitled: nothing is revoked, the judgment is returned.
    let (w, material) = requested_world().await;
    let kept = judged(&w, None, ADMIN, material, retry).await.unwrap();
    assert_eq!(kept.stage, DeletionStageWire::Removing);
}

#[tokio::test]
async fn current_entitlement_read_progress_after_the_registrants_membership_is_removed_during_the_judgment(
) {
    registrants_membership_removed_during_the_judgment(false).await;
}

#[tokio::test]
async fn current_entitlement_retry_removal_after_the_registrants_membership_is_removed_during_the_judgment(
) {
    registrants_membership_removed_during_the_judgment(true).await;
}

#[tokio::test]
async fn current_entitlement_read_progress_and_retry_removal_after_the_administrator_grant_revoked_during_the_judgment(
) {
    for retry in [false, true] {
        let (w, material) = requested_world().await;
        assert_eq!(
            judged(&w, Some(Revoke::Admin(ADMIN)), ADMIN, material, retry).await,
            Err(WorkbenchError::NotFound),
            "the grant was revoked while the judgment was read (retry: {retry})"
        );

        // With the grant revoked in advance the registrant is still a member
        // and still gets the judgment.
        let (w, material) = requested_world().await;
        w.revoke(ADMIN).await;
        let kept = judged(&w, None, MEMBER, material, retry).await.unwrap();
        assert_eq!(kept.stage, DeletionStageWire::Removing);
    }
}

#[tokio::test]
async fn current_entitlement_a_continuing_administrator_keeps_the_answer_when_the_registrants_membership_is_removed(
) {
    for retry in [false, true] {
        let (w, material) = requested_world().await;
        let kept = judged(&w, Some(Revoke::Membership(MEMBER)), ADMIN, material, retry)
            .await
            .unwrap();
        assert_eq!(kept.stage, DeletionStageWire::Removing);
        assert!(kept.reasons.contains(&DeletionReasonWire::TextsNotRemoved));
    }
}
