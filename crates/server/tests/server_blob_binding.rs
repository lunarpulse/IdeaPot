// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The server judges a deletion's file removal only from the blob store the
//! ledger is bound to (8.37).
//!
//! In-process like `material_deletion_progress_access.rs`: the real
//! `submit_workbench`, `read_workbench_deletion_progress` and
//! `retry_workbench_deletion` over a file material whose original sits in
//! store A, the store the ledger is bound to. The server's own deletion
//! runtime is composed with another store (empty, marked by another
//! installation) or with an unbound ledger, and every judgment it gives must
//! stay `removing` with `blobs-not-removed` while A keeps the original; with
//! the right store, or once the operator binds, the same request is confirmed.
//!
//! One process owns one global `DeletionRuntime`, so the runtime is built once
//! over a switchable store and a switchable ledger tracker, and each test takes
//! its turn, picks the server's store and gets a fresh tracker (bound or not).
//! `composed_blobs` is the only line that says how the runtime's blob store is
//! composed from the configured store and the tracker.
#![cfg(feature = "server")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod support {
    pub mod workbench;
}

use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};

use async_trait::async_trait;
use ideapot_application::recovery_erasure::RestoredErasurePorts;
use ideapot_application::recovery_replay::ReplayPorts;
use ideapot_application::testkit::{
    acquisition_stub::AcquisitionStub,
    blob_memory::MemoryBlobStore,
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
    fakes::make_in_memory_ledger,
    panic_adapters::PanicId,
    recovery_memory::MemoryRecoveryRecord,
    render_stub::StubContentRenderPort,
    retention_memory::MemoryRetention,
};
use ideapot_application::*;
use ideapot_kernel::{hashchain::EventHeader, Uuid};
use ideapot_web::{
    app_state::{init_app_state, init_deletion_runtime, AppState, DeletionRuntime},
    workbench::{read_workbench_deletion_progress, retry_workbench_deletion},
};
use ideapot_wire::workbench::*;
use support::workbench::{actor, memo, submit};

/// The id the ledger is bound to and store A is marked with.
const STORE_A: Uuid = Uuid::from_u128(0x37_0001);
/// The id of another installation.
const OTHER_INSTALLATION: Uuid = Uuid::from_u128(0x37_0002);

/// The blob store the server is configured with: one of the tests' stores,
/// picked per test. It reads and writes like the store behind it, marker
/// included, and is never itself the ledger's store.
#[derive(Default)]
struct SwitchStore {
    current: Mutex<MemoryBlobStore>,
}

impl SwitchStore {
    fn select(&self, store: &MemoryBlobStore) {
        *self.current.lock().unwrap() = store.clone();
    }

    fn now(&self) -> MemoryBlobStore {
        self.current.lock().unwrap().clone()
    }
}

#[async_trait]
impl BlobStorePort for SwitchStore {
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        self.now().put(key, bytes).await
    }

    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        self.now().get(reference).await
    }

    async fn delete(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        self.now().delete(key).await
    }
}

#[async_trait]
impl BlobEraserPort for SwitchStore {
    async fn confirm_unretained(&self) -> Result<(), BlobStoreError> {
        self.now().confirm_unretained().await
    }

    async fn confirm_key_unretained(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        self.now().confirm_key_unretained(key).await
    }
}

#[async_trait]
impl BlobStoreIdentityPort for SwitchStore {
    async fn read_identity(&self) -> Result<Option<Uuid>, BlobStoreError> {
        self.now().read_identity().await
    }

    async fn write_identity(&self, id: Uuid) -> Result<(), BlobStoreError> {
        self.now().write_identity(id).await
    }

    async fn holds_objects(&self) -> Result<bool, BlobStoreError> {
        self.now().holds_objects().await
    }
}

/// The ledger's statements tracker, replaced by a fresh one per test so that a
/// test starts with an unbound ledger and binds it (or not) itself.
struct SwitchRetention {
    current: Mutex<Arc<MemoryRetention>>,
}

impl SwitchRetention {
    fn now(&self) -> Arc<MemoryRetention> {
        self.current.lock().unwrap().clone()
    }

    /// A fresh, unbound tracker, which is returned.
    fn reset(&self) -> Arc<MemoryRetention> {
        let fresh = Arc::new(MemoryRetention::new());
        *self.current.lock().unwrap() = fresh.clone();
        fresh
    }
}

#[async_trait]
impl RetentionTrackerPort for SwitchRetention {
    async fn register(&self, copy: &RetainedCopy) -> Result<RetainedCopy, PortError> {
        self.now().register(copy).await
    }

    async fn mark_gone(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        label: &str,
        at_micros: i64,
        evidence: GoneEvidence,
    ) -> Result<Option<RetainedCopy>, PortError> {
        self.now()
            .mark_gone(request_event_id, kind, label, at_micros, evidence)
            .await
    }

    async fn attest(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        at_micros: i64,
    ) -> Result<(), PortError> {
        self.now().attest(request_event_id, kind, at_micros).await
    }

    async fn load(&self, request_event_id: Uuid) -> Result<RetentionRecords, PortError> {
        self.now().load(request_event_id).await
    }

    async fn blob_store_binding(&self) -> Result<Option<Uuid>, PortError> {
        self.now().blob_store_binding().await
    }

    async fn bind_blob_store(&self, store_id: Uuid) -> Result<Uuid, PortError> {
        self.now().bind_blob_store(store_id).await
    }
}

/// The deletion runtime's blob store, composed from the store the server is
/// configured with and the ledger's tracker: the production composition,
/// `ideapot_server::deletion_blob_eraser` (8.37).
fn composed_blobs(
    configured: Arc<SwitchStore>,
    retention: Arc<dyn RetentionTrackerPort>,
) -> Arc<dyn BlobEraserPort> {
    ideapot_server::deletion_blob_eraser(configured, retention)
}

/// Everything the global app state and deletion runtime were built over.
struct World {
    store: Arc<MemoryCommitPort>,
    clock: Arc<FakeClock>,
    configured: Arc<SwitchStore>,
    retention: Arc<SwitchRetention>,
    owner: Uuid,
    topic: Uuid,
    /// Tests share the runtime, so they run one at a time.
    turns: tokio::sync::Mutex<()>,
    cases: AtomicU64,
    fixtures: AtomicU64,
}

static WORLD: tokio::sync::OnceCell<World> = tokio::sync::OnceCell::const_new();

async fn world() -> &'static World {
    WORLD.get_or_init(build_world).await
}

async fn build_world() -> World {
    let owner = Uuid::from_u128(0x37_0100);
    let store = Arc::new(MemoryCommitPort::default());
    let recorder = Arc::new(MemoryRecoveryRecord::default());
    recorder.init(Uuid::from_u128(0x37_5001)).await.unwrap();
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Blob binding topic".into(),
            purpose: "Purpose".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
    let configured = Arc::new(SwitchStore::default());
    let retention = Arc::new(SwitchRetention {
        current: Mutex::new(Arc::new(MemoryRetention::new())),
    });
    let (writer, reader) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(writer),
        ledger_reader: Box::new(reader),
        renderer: Box::new(StubContentRenderPort::new()),
        acquisition: Box::new(AcquisitionStub::with_error(
            ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                "unused".into(),
            ),
        )),
        id_port: Box::new(FakeId::new(500, 5000)),
        clock_port: clock.clone(),
        identity: Box::new(RequestIdentity),
        cursor: Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
        topic_commit: Some(Arc::new(RecordingCommitPort::new(
            store.clone(),
            recorder.clone(),
        ))),
        topic_content: Some(store.clone()),
        // The attachment API keeps the plain store; only the deletion runtime
        // composes the configured store differently.
        blob_store: Some(Arc::new(MemoryBlobStore::new())),
        topic_access: Some(store.clone()),
        topic_list: None,
        workbench_read: Some(store.clone()),
        data_processing_read: None,
        ai_session_read: Some(store.clone()),
        ai_model: None,
        ai_model_id: None,
        ai_question_limit: None,
        ai_context_input_budget: None,
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
        connector: None,
    });
    init_deletion_runtime(DeletionRuntime {
        eraser: store.clone(),
        blobs: Some(composed_blobs(configured.clone(), retention.clone())),
        retention: retention.clone(),
        record: Some(recorder.clone()),
        ledger: store.clone() as Arc<dyn LedgerReaderPort>,
        approvals: store.clone(),
    });
    World {
        store,
        clock,
        configured,
        retention,
        owner,
        topic,
        turns: tokio::sync::Mutex::new(()),
        cases: AtomicU64::new(0),
        fixtures: AtomicU64::new(0),
    }
}

fn reference(content: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(content),
        version: 1,
    }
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

impl World {
    /// Appends one fixture event to `stream` at its current version.
    async fn append(&self, stream: Uuid, event: DomainEvent, writes: Vec<ContentWrite>) {
        let n = u128::from(self.fixtures.fetch_add(1, Ordering::SeqCst));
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
                    header: EventHeader {
                        schema_version: 1,
                        event_id: Uuid::from_u128(0x37_E000_0000 + n),
                        causation_id: Uuid::from_u128(0xdead),
                        correlation_id: Uuid::from_u128(0xdead),
                        actor: actor(self.owner).actor,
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
                        principal_id: self.owner,
                        command_type: "Fixture".into(),
                        scope_marker: stream.to_string(),
                        key: Uuid::from_u128(0x37_F000_0000 + n),
                    },
                    request_digest: [0; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .unwrap();
    }

    /// Registers the file material number `number` whose original is `blob`.
    async fn register(&self, number: u128, blob: BlobRef) -> Uuid {
        let material = Uuid::from_u128(0x37_A000 + number);
        let base = 0x37_A100 + number * 10;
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
                registered_by: self.owner,
                attachment: Some(pdf(blob)),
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
        material
    }
}

/// One file material whose original sits in store A, the store a ledger is
/// (or is not yet) bound to. Holds the turn on the shared runtime.
struct Case {
    world: &'static World,
    _turn: tokio::sync::MutexGuard<'static, ()>,
    retention: Arc<MemoryRetention>,
    a: MemoryBlobStore,
    material: Uuid,
    original: BlobRef,
    bytes: Vec<u8>,
}

impl Case {
    /// A fresh unbound ledger and store A, marked with [`STORE_A`] and holding
    /// the original of a registered file material. The server is not yet
    /// pointed at any store: the test picks it.
    async fn new() -> Self {
        let world = world().await;
        let turn = world.turns.lock().await;
        let retention = world.retention.reset();
        let number = u128::from(world.cases.fetch_add(1, Ordering::SeqCst));
        let a = MemoryBlobStore::new();
        a.write_identity(STORE_A).await.unwrap();
        let bytes = payload(&format!("original {number}"));
        let original = a
            .put(BlobKey(Uuid::from_u128(0x37_B000 + number)), bytes.clone())
            .await
            .unwrap();
        let material = world.register(number, original).await;
        Self {
            world,
            _turn: turn,
            retention,
            a,
            material,
            original,
            bytes,
        }
    }

    /// The operator ran `deletion-store bind` for store A.
    async fn bind_ledger_to_a(&self) {
        assert_eq!(
            self.retention.bind_blob_store(STORE_A).await.unwrap(),
            STORE_A
        );
    }

    /// The server is configured with `store` from now on.
    fn serve_from(&self, store: &MemoryBlobStore) {
        self.world.configured.select(store);
    }

    /// The registrant's request: accepted, and the server removes once.
    /// Returns the request event's id.
    async fn request(&self) -> Uuid {
        submit(
            self.world.owner,
            Uuid::now_v7(),
            self.world.topic,
            WorkbenchActionWire::RequestMaterialDeletion {
                material_id: self.material,
            },
        )
        .await
        .expect("the registrant's request is accepted");
        self.world
            .store
            .events()
            .into_iter()
            .find(|recorded| {
                recorded.header.stream_id == self.material
                    && matches!(recorded.event, DomainEvent::MaterialDeletionRequested(_))
            })
            .expect("the request stands")
            .header
            .event_id
    }

    async fn progress(&self) -> DeletionProgressWire {
        with_request_principal(
            Some(actor(self.world.owner)),
            read_workbench_deletion_progress(
                self.world.topic.to_string(),
                self.material.to_string(),
            ),
        )
        .await
        .expect("progress")
    }

    async fn check_again(&self) -> DeletionProgressWire {
        with_request_principal(
            Some(actor(self.world.owner)),
            retry_workbench_deletion(self.world.topic.to_string(), self.material.to_string()),
        )
        .await
        .expect("check again")
    }

    /// The operator states, through the store the ledger is bound to, that
    /// both inventories are complete. Reading must show the original removed
    /// first, so it is taken out of A for the statements.
    async fn attest_through_a(&self, request: Uuid) {
        self.a.delete(&self.original.key).await.unwrap();
        let w = self.world;
        let eraser: &dyn BlobEraserPort = &self.a;
        for kind in CopyKind::ALL {
            attest_inventory(
                RestoredErasurePorts {
                    replay: ReplayPorts {
                        commit: w.store.as_ref(),
                        ledger: w.store.as_ref(),
                        approvals: w.store.as_ref(),
                        ids: &PanicId,
                        clock: w.clock.as_ref(),
                    },
                    workbench: w.store.as_ref(),
                    sessions: w.store.as_ref(),
                    text: w.store.as_ref(),
                    blobs: Some(eraser),
                },
                &*self.retention,
                w.topic,
                request,
                kind,
            )
            .await
            .expect("the inventory is attested");
        }
    }

    /// The original is in store A again (the wrong-store cases: nothing the
    /// server did could have touched it).
    async fn restore_original_to_a(&self) {
        self.a
            .put(self.original.key, self.bytes.clone())
            .await
            .unwrap();
    }

    async fn assert_original_in_a(&self) {
        assert_eq!(
            self.a
                .get(&self.original)
                .await
                .expect("A keeps the original"),
            self.bytes
        );
    }

    fn removing(&self, reasons: Vec<DeletionReasonWire>) -> DeletionProgressWire {
        DeletionProgressWire {
            material_id: self.material,
            stage: DeletionStageWire::Removing,
            reasons,
            outside_copy: false,
            remote_original: false,
        }
    }

    fn remaining(&self) -> DeletionProgressWire {
        DeletionProgressWire {
            material_id: self.material,
            stage: DeletionStageWire::Remaining,
            reasons: vec![DeletionReasonWire::InventoryUnattested],
            outside_copy: false,
            remote_original: false,
        }
    }

    fn confirmed(&self) -> DeletionProgressWire {
        DeletionProgressWire {
            material_id: self.material,
            stage: DeletionStageWire::Confirmed,
            reasons: vec![],
            outside_copy: false,
            remote_original: false,
        }
    }
}

/// The server's store is not the one the ledger is bound to: the first removal
/// reads nothing removed, and neither does "check again", progress or the
/// statements-complete state that follows; A keeps the original.
async fn assert_wrong_store_confirms_nothing(case: &Case, wrong: &MemoryBlobStore) {
    case.bind_ledger_to_a().await;
    case.serve_from(wrong);
    let request = case.request().await;
    // Straight after the request's own removal pass: the file is not read
    // removed, whatever the inventories say.
    assert_eq!(
        case.progress().await,
        case.removing(vec![
            DeletionReasonWire::BlobsNotRemoved,
            DeletionReasonWire::InventoryUnattested,
        ])
    );
    // Only the file is open: the operator's statements were made through the
    // ledger's own store and the original is in it still.
    case.attest_through_a(request).await;
    case.restore_original_to_a().await;
    let open = case.removing(vec![DeletionReasonWire::BlobsNotRemoved]);
    assert_eq!(case.progress().await, open);
    assert_eq!(case.check_again().await, open);
    assert_eq!(case.check_again().await, open);
    assert_eq!(case.progress().await, open);
    case.assert_original_in_a().await;
}

#[tokio::test]
async fn server_blob_binding_an_empty_store_confirms_no_removal() {
    let case = Case::new().await;
    let empty = MemoryBlobStore::new();
    assert_wrong_store_confirms_nothing(&case, &empty).await;
    // Judging marks nothing: the empty store is still empty and unmarked.
    assert_eq!(empty.read_identity().await.unwrap(), None);
    assert!(!empty.holds_objects().await.unwrap());
}

#[tokio::test]
async fn server_blob_binding_another_installations_store_confirms_no_removal() {
    let case = Case::new().await;
    let foreign = MemoryBlobStore::new();
    foreign.write_identity(OTHER_INSTALLATION).await.unwrap();
    assert_wrong_store_confirms_nothing(&case, &foreign).await;
    assert_eq!(
        foreign.read_identity().await.unwrap(),
        Some(OTHER_INSTALLATION)
    );
    assert!(!foreign.holds_objects().await.unwrap());
}

#[tokio::test]
async fn server_blob_binding_an_unbound_ledger_works_until_the_operator_binds() {
    let case = Case::new().await;
    // The server's store is A itself, marked, but the ledger was never bound
    // (an installation from before 8.30).
    case.serve_from(&case.a);
    let request = case.request().await;
    assert_eq!(
        case.progress().await,
        case.removing(vec![
            DeletionReasonWire::BlobsNotRemoved,
            DeletionReasonWire::InventoryUnattested,
        ])
    );
    // Ordinary requests proceed unbound, and the text of the request is gone:
    // only the file's confirmation waits.
    submit(
        case.world.owner,
        Uuid::now_v7(),
        case.world.topic,
        memo("Another memo", "Topic members"),
    )
    .await
    .expect("an ordinary request works on an unbound ledger");
    case.attest_through_a(request).await;
    let open = case.removing(vec![DeletionReasonWire::BlobsNotRemoved]);
    assert_eq!(case.progress().await, open);
    assert_eq!(case.check_again().await, open);

    // The operator binds the running installation: the next judgments confirm
    // without a restart.
    case.bind_ledger_to_a().await;
    assert_eq!(case.check_again().await, case.confirmed());
    assert_eq!(case.progress().await, case.confirmed());
}

#[tokio::test]
async fn server_blob_binding_the_ledgers_own_store_confirms_the_removal() {
    let case = Case::new().await;
    case.bind_ledger_to_a().await;
    case.serve_from(&case.a);
    let request = case.request().await;
    // The request's own removal took the original out of A and the bound
    // store proves it gone; only the operator's statements are open.
    assert_eq!(case.progress().await, case.remaining());
    assert!(case.a.get(&case.original).await.is_err());
    case.attest_through_a(request).await;
    assert_eq!(case.progress().await, case.confirmed());
    assert_eq!(case.check_again().await, case.confirmed());
}
