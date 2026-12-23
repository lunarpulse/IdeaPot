// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Refresh from source and adoption (epic 11, entry 6) against the in-memory
//! ledger and the stub fetch port: what each outcome records (counted as
//! events, content writes, receipts, fetches and credential reads), that an
//! observation moves nothing the topic derived, that only an adoption goes
//! through the workbench's revision path, how an access loss and its
//! restoration close, and that nothing of the newer version reaches another
//! member.

use ideapot_wire::MessageCodeWire;
use std::future::Future;
use std::pin::Pin;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::{
    adopt_online_material_version,
    connectors_config::ConnectorsConfig,
    handle_membership, handle_open_topic, handle_share_items, handle_workbench,
    refresh_online_material, register_online_material,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        connector_stub::{
            open_admission, seed_connector_material, seed_connector_scope, seed_git_material,
        },
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    AccessReadPort, Actor, ActorKind, CommandExecutionGuard, CommitBatch, CommitPort,
    CommitReceipt, ConnectorAdmission, ConnectorIssue, ConnectorPorts, ConnectorScopeEvent,
    ConnectorScopeRevoked, ConnectorVersion, ContentDigest, ContentRef, DomainEvent, EventHeader,
    ExpectedStreamVersion, FetchedBody, IdempotencyKey, IdempotencyRecord, LedgerReaderPort,
    MembershipAction, MembershipRequest, OnlineFormat, OpenTopicRequest, PortError, Principal,
    RecordedDomainEvent, ShareItemsPorts, SharingService, TopicAccessSnapshot,
    TopicWorkbenchService, Uuid, WebFetchOutcome, WorkbenchCommandPorts, WorkbenchError,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_wire::{
    connector::{
        online_could_not_refresh, AdoptOnlineVersionRequestWire, AdoptOnlineVersionWire,
        OnlineExpectationWire, OnlineMaterialRegisterWire, RefreshOnlineMaterialRequestWire,
        RefreshOnlineMaterialWire, RefreshOnlineOutcomeWire,
    },
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire},
    workbench::{
        MaterialCitationWire, TopicWorkbenchWire, WorkbenchActionWire, WorkbenchCommandWire,
    },
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
const MEMBER: u128 = 2;
const OUTSIDER: u128 = 99;
const NOW_MS: i64 = 1_700_000_000_000;
const FILE: &str = "fake-auth-docs-token";

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "origins": ["http://connector-fake:8090"],
    "auth": {"scheme": "none"} },
  { "id": "fake-auth-docs", "kind": "web", "label": "Fake authenticated docs",
    "boundary": "connection_internal", "network": "private",
    "origins": ["http://auth-docs.connector-fake.test:8090"],
    "auth": {"scheme": "bearer", "secret_file": "fake-auth-docs-token"},
    "allow_http_credentials": true } ] }"#;

const ELSEWHERE_CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "origins": ["http://elsewhere.test:8090"],
    "auth": {"scheme": "none"} } ] }"#;

const NO_PLAIN_CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-auth-docs", "kind": "web", "label": "Fake authenticated docs",
    "boundary": "connection_internal", "network": "private",
    "origins": ["http://auth-docs.connector-fake.test:8090"],
    "auth": {"scheme": "bearer", "secret_file": "fake-auth-docs-token"},
    "allow_http_credentials": true } ] }"#;

const DOC: &str = "http://connector-fake:8090/docs/plain.md";
const SECOND_DOC: &str = "http://connector-fake:8090/docs/second.md";
const AUTH_DOC: &str = "http://auth-docs.connector-fake.test:8090/docs/secret.md";
const V1: &str = "# Plan\nversion one\n";
const V2: &str = "# Plan\nversion two\n";
const V3: &str = "# Plan\nversion three\n";

// The fixed sentences and names, written out here independently of the
// service.
const NOT_REGISTRANT_REFRESH: MessageCodeWire = MessageCodeWire::OnlineNotRegistrant;
const NOT_REGISTRANT_ADOPT: MessageCodeWire = MessageCodeWire::OnlineNotRegistrant;
const NO_SOURCE: MessageCodeWire = MessageCodeWire::OnlineNoSource;
const UNCONFIRMED: MessageCodeWire = MessageCodeWire::OnlineRefreshUnconfirmed;
const SHARED: MessageCodeWire = MessageCodeWire::StopSharingFirst;
const UNAVAILABLE_TO_YOU: MessageCodeWire = MessageCodeWire::OnlineAdoptUnavailable;
const NO_NEWER: MessageCodeWire = MessageCodeWire::OnlineNoNewer;
const STALE: MessageCodeWire = MessageCodeWire::OnlineAdoptStale;
const SCOPE_REVOKED: MessageCodeWire = MessageCodeWire::OnlineScopeRevoked;
const WITHDRAWN: MessageCodeWire = MessageCodeWire::MaterialWithdrawn;
const LOST_REASON: &str = "The source denied access or no longer has this document.";
const ADOPT_REASON: &str = "Adopted the newer version found at the source.";
const RESTORED_LINE: &str = "The source answered again when refreshed.";

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn human(n: u128) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id(n).to_string(),
        },
    }
}

fn invalid(code: MessageCodeWire) -> WorkbenchError {
    WorkbenchError::Invalid(code)
}

fn sha(text: &str) -> String {
    ContentDigest::of(text.as_bytes()).to_string()
}

fn page(address: &str, body: &str, etag: Option<&str>) -> WebFetchOutcome {
    WebFetchOutcome::Fetched(FetchedBody {
        final_address: address.into(),
        format: OnlineFormat::Markdown,
        bytes: body.as_bytes().to_vec(),
        etag: etag.map(str::to_owned),
    })
}

fn failed(issue: ConnectorIssue) -> WebFetchOutcome {
    WebFetchOutcome::Failed(issue)
}

fn refreshed(
    outcome: RefreshOnlineOutcomeWire,
    newer: bool,
    version: u64,
) -> RefreshOnlineMaterialWire {
    RefreshOnlineMaterialWire {
        outcome,
        newer,
        version,
        reason: None,
        cursor: None,
    }
}

/// The answer without its cursor, which only says where it was committed.
fn bare(mut answer: RefreshOnlineMaterialWire) -> RefreshOnlineMaterialWire {
    answer.cursor = None;
    answer
}

struct Recording {
    store: Arc<MemoryCommitPort>,
    batches: Mutex<Vec<CommitBatch>>,
    /// A batch committed straight to the store just before the next commit,
    /// as a competing request that wins the race after the command read.
    before_commit: Mutex<Option<CommitBatch>>,
    /// Drops the judged batch's topic snapshot guard, so that only its
    /// stream-version fences can refuse it.
    without_topic_guard: AtomicBool,
}

#[async_trait]
impl CommitPort for Recording {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.store.acquire_command_guard(key).await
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

    async fn commit(&self, mut batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        let competing = self.before_commit.lock().take();
        if let Some(competing) = competing {
            self.store.commit(competing).await?;
        }
        if self.without_topic_guard.load(Ordering::SeqCst) {
            batch.topic_guard = None;
        }
        self.batches.lock().push(batch.clone());
        self.store.commit(batch).await
    }
}

#[async_trait]
impl WorkbenchReadPort for Recording {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        self.store.workbench_snapshot(topic_id).await
    }
}

#[async_trait]
impl AccessReadPort for Recording {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshots(principal).await
    }
}

/// What a command wrote or used, counted from the store and the stub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tally {
    events: usize,
    content: usize,
    receipts: usize,
    fetches: usize,
    reads: usize,
}

impl Tally {
    fn plus(
        self,
        events: usize,
        content: usize,
        receipts: usize,
        fetches: usize,
        reads: usize,
    ) -> Self {
        Self {
            events: self.events + events,
            content: self.content + content,
            receipts: self.receipts + receipts,
            fetches: self.fetches + fetches,
            reads: self.reads + reads,
        }
    }
}

struct World {
    store: Arc<MemoryCommitPort>,
    rec: Arc<Recording>,
    stub: Arc<ideapot_application::testkit::connector_stub::StubConnectorFetch>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    grant: Uuid,
    next_command: AtomicUsize,
    admission: ConnectorAdmission,
}

impl World {
    async fn new() -> Self {
        Self::with(CONFIG).await
    }

    async fn with(config: &str) -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        store.set_handle(id(OWNER), "owner");
        store.set_handle(id(MEMBER), "mina");
        let ids = FakeId::new(1_000_000, 1_000);
        let clock = Arc::new(FakeClock::new(NOW_MS));
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: id(0xC0DE_0000),
                title: "Refresh".into(),
                purpose: "Keep the source current".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id;
        let grant = seed_connector_scope(
            store.as_ref(),
            store.as_ref(),
            topic,
            "fake-docs",
            "http://connector-fake:8090",
            "/",
        )
        .await;
        seed_connector_scope(
            store.as_ref(),
            store.as_ref(),
            topic,
            "fake-auth-docs",
            "http://auth-docs.connector-fake.test:8090",
            "/",
        )
        .await;
        let world = Self {
            rec: Arc::new(Recording {
                store: store.clone(),
                batches: Mutex::new(Vec::new()),
                before_commit: Mutex::new(None),
                without_topic_guard: AtomicBool::new(false),
            }),
            stub: Arc::new(
                ideapot_application::testkit::connector_stub::StubConnectorFetch::new(
                    ConnectorsConfig::parse(config).expect("config"),
                ),
            ),
            store,
            ids,
            clock,
            topic,
            grant,
            next_command: AtomicUsize::new(1),
            admission: open_admission(),
        };
        world.membership(MEMBER, MembershipAction::Admit).await;
        world
    }

    fn command(&self) -> Uuid {
        id(0xC0DE_1000 + self.next_command.fetch_add(1, Ordering::SeqCst) as u128)
    }

    async fn membership(&self, member: u128, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            MembershipRequest {
                command_id: self.command(),
                topic_id: self.topic,
                member_id: id(member),
                action,
            },
        )
        .await
        .expect("membership");
    }

    fn ports(&self) -> ConnectorPorts<'_> {
        ConnectorPorts {
            commit: self.rec.as_ref(),
            reads: self.rec.as_ref(),
            access: self.rec.as_ref(),
            fetch: self.stub.as_ref(),
            ids: &self.ids,
            content: self.store.as_ref(),
            ledger: self.store.as_ref(),
            admission: &self.admission,
            clock: self.clock.as_ref(),
        }
    }

    fn tally(&self) -> Tally {
        let batches = self.rec.batches.lock();
        Tally {
            events: self.store.event_count(),
            content: batches.iter().map(|batch| batch.content_writes.len()).sum(),
            receipts: batches.len(),
            fetches: self.stub.calls().len(),
            reads: self.stub.credential_reads().len(),
        }
    }

    /// The events recorded after the first `from`, in order.
    fn events_since(&self, from: usize) -> Vec<DomainEvent> {
        self.store
            .events()
            .into_iter()
            .skip(from)
            .map(|recorded| recorded.event)
            .collect()
    }

    fn text(&self, reference: &ContentRef) -> String {
        self.store.content(reference).expect("stored content")
    }

    /// Serves `body` (with `etag`) at `address`.
    fn serve(&self, address: &str, body: &str, etag: Option<&str>) {
        self.stub.script(address, page(address, body, etag));
    }

    /// Registers `address` as served now (`"v1"` as its ETag), as `who`.
    async fn register_as(&self, who: u128, address: &str, body: &str) -> Uuid {
        self.serve(address, body, Some("\"v1\""));
        let connection = if address == AUTH_DOC {
            "fake-auth-docs"
        } else {
            "fake-docs"
        };
        register_online_material(
            &self.ports(),
            &human(who),
            OnlineMaterialRegisterWire {
                topic_id: self.topic,
                command_id: self.command(),
                connection: connection.into(),
                address: address.into(),
                title: "Plan".into(),
                expectation: OnlineExpectationWire::Fetched { sha256: sha(body) },
            },
        )
        .await
        .expect("register")
        .material_id
    }

    async fn register(&self, address: &str, body: &str) -> Uuid {
        self.register_as(OWNER, address, body).await
    }

    async fn register_unconfirmed(&self, address: &str) -> Uuid {
        register_online_material(
            &self.ports(),
            &human(OWNER),
            OnlineMaterialRegisterWire {
                topic_id: self.topic,
                command_id: self.command(),
                connection: "fake-docs".into(),
                address: address.into(),
                title: "Plan".into(),
                expectation: OnlineExpectationWire::Unconfirmed,
            },
        )
        .await
        .expect("register unconfirmed")
        .material_id
    }

    fn refresh_request(
        &self,
        command: Uuid,
        material: Uuid,
        version: u64,
    ) -> RefreshOnlineMaterialRequestWire {
        RefreshOnlineMaterialRequestWire {
            topic_id: self.topic,
            command_id: command,
            material_id: material,
            expected_version: version,
        }
    }

    async fn refresh_as(
        &self,
        who: u128,
        command: Uuid,
        material: Uuid,
        version: u64,
    ) -> Result<RefreshOnlineMaterialWire, WorkbenchError> {
        refresh_online_material(
            &self.ports(),
            &human(who),
            self.refresh_request(command, material, version),
        )
        .await
    }

    async fn refresh(
        &self,
        material: Uuid,
        version: u64,
    ) -> Result<RefreshOnlineMaterialWire, WorkbenchError> {
        self.refresh_as(OWNER, self.command(), material, version)
            .await
    }

    async fn adopt_as(
        &self,
        who: u128,
        command: Uuid,
        material: Uuid,
        version: u64,
        sha256: &str,
    ) -> Result<AdoptOnlineVersionWire, WorkbenchError> {
        adopt_online_material_version(
            &self.ports(),
            &human(who),
            AdoptOnlineVersionRequestWire {
                topic_id: self.topic,
                command_id: command,
                material_id: material,
                expected_version: version,
                sha256: sha256.into(),
            },
        )
        .await
    }

    async fn adopt(
        &self,
        material: Uuid,
        version: u64,
        sha256: &str,
    ) -> Result<AdoptOnlineVersionWire, WorkbenchError> {
        self.adopt_as(OWNER, self.command(), material, version, sha256)
            .await
    }

    fn workbench(&self) -> TopicWorkbenchService {
        TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn view(&self, who: u128) -> TopicWorkbenchWire {
        self.workbench()
            .read(id(who), self.topic)
            .await
            .expect("read")
    }

    async fn execute(
        &self,
        who: u128,
        action: WorkbenchActionWire,
    ) -> Result<ideapot_wire::workbench::WorkbenchResultWire, WorkbenchError> {
        handle_workbench(
            WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            WorkbenchCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
    }

    async fn cite(&self, evidence: &[(Uuid, u64)]) -> Uuid {
        self.execute(
            OWNER,
            WorkbenchActionWire::RecordClaim {
                body: "Claim".into(),
                form: "Claim".into(),
                state: "Verified fact".into(),
                evidence: evidence
                    .iter()
                    .map(|(material_id, version)| MaterialCitationWire {
                        material_id: *material_id,
                        version: *version,
                    })
                    .collect(),
                condition: None,
                review_result: Some("Checked".into()),
                scope: None,
                interprets: Vec::new(),
            },
        )
        .await
        .expect("claim")
        .target_id
    }

    async fn team_material(&self) -> Uuid {
        self.execute(
            OWNER,
            WorkbenchActionWire::RegisterMaterial {
                filename: "memo.md".into(),
                title: "Team memo".into(),
                body: "Unrelated team text".into(),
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
        .expect("team material")
        .target_id
    }

    async fn withdraw(&self, material: Uuid) {
        self.execute(
            OWNER,
            WorkbenchActionWire::WithdrawMaterial {
                material_id: material,
                reason: "Not needed".into(),
            },
        )
        .await
        .expect("withdraw");
    }

    /// Shares `material` with `recipient` through the sharing commands.
    async fn share(&self, material: Uuid, recipient: u128) {
        let request = SharingPreviewRequestWire {
            topic_id: self.topic,
            items: vec![ShareSelectionWire::Material {
                material_id: material,
            }],
            recipients: vec![id(recipient)],
        };
        let preview = self
            .sharing()
            .preview(id(OWNER), request.clone())
            .await
            .expect("preview");
        handle_share_items(
            ShareItemsPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                sessions: self.store.clone(),
                content: self.store.clone(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(OWNER),
            ShareItemsWire {
                command_id: self.command(),
                topic_id: self.topic,
                items: request.items,
                recipients: request.recipients,
                expected_versions: preview.expected_versions,
            },
        )
        .await
        .expect("share");
    }

    fn sharing(&self) -> SharingService {
        SharingService::new(self.store.clone(), self.store.clone(), self.store.clone())
    }

    async fn revoke_scope(&self) {
        revoke(&self.store, self.topic, self.grant).await;
    }
}

/// Revokes the grant straight through the commit port.
async fn revoke(store: &MemoryCommitPort, topic: Uuid, grant: Uuid) {
    let stream = ideapot_application::connector_scope_stream_id(topic);
    let version = store.load_events(stream).await.unwrap().len() as u64;
    let event = DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
        ConnectorScopeRevoked {
            topic_id: topic,
            grant_id: grant,
            revoked_by: id(OWNER),
        },
    ));
    store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version,
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: Uuid::from_u128(0xBEEF_0001 + version as u128),
                    causation_id: grant,
                    correlation_id: grant,
                    actor: human(OWNER).actor,
                    recorded_at: 1,
                    stream_id: stream,
                    payload: ideapot_application::canonicalize(&event),
                },
                event,
            }],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(OWNER),
                    command_type: "RevokeFixture".into(),
                    scope_marker: topic.to_string(),
                    key: Uuid::from_u128(0xBEEF_1000 + version as u128),
                },
                request_digest: [0; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("revoke");
}

/// The request to delete `material` as a batch the store commits directly, on
/// the material's own stream at its current version.
async fn deletion_request(
    store: &MemoryCommitPort,
    topic: Uuid,
    material: Uuid,
    version: u64,
) -> CommitBatch {
    let stream_version = store.load_events(material).await.unwrap().len() as u64;
    let event =
        DomainEvent::MaterialDeletionRequested(ideapot_application::MaterialDeletionRequested {
            schema_version: 1,
            topic_id: topic,
            material_id: material,
            material_version: version,
            requested_by: id(OWNER),
        });
    CommitBatch {
        topic_guard: None,
        expected_versions: vec![ExpectedStreamVersion {
            stream_id: material,
            version: stream_version,
        }],
        events: vec![RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(0xDE1E_0001),
                causation_id: material,
                correlation_id: material,
                actor: human(OWNER).actor,
                recorded_at: 1,
                stream_id: material,
                payload: ideapot_application::canonicalize(&event),
            },
            event,
        }],
        content_writes: Vec::new(),
        attachment_writes: Vec::new(),
        reservation_judged_at_micros: None,
        idempotency: IdempotencyRecord {
            key: IdempotencyKey {
                principal_id: id(OWNER),
                command_type: "RequestFixture".into(),
                scope_marker: topic.to_string(),
                key: Uuid::from_u128(0xDE1E_1000),
            },
            request_digest: [0; 32],
            result_bytes: Vec::new(),
        },
    }
}

fn on_first_fetch<F: Future<Output = ()> + Send + 'static>(
    world: &World,
    act: impl Fn() -> F + Send + Sync + 'static,
) {
    let calls = Arc::new(AtomicUsize::new(0));
    world.stub.on_fetch(Box::new(move || {
        let pending = (calls.fetch_add(1, Ordering::SeqCst) == 0).then(&act);
        Box::pin(async move {
            if let Some(pending) = pending {
                pending.await;
            }
        }) as Pin<Box<dyn Future<Output = ()> + Send>>
    }));
}

/// Everything about the claims and the topic that an observation must not move.
async fn derived(w: &World, who: u128) -> (u64, Vec<u8>, Vec<(Uuid, bool)>) {
    let view = w.view(who).await;
    (
        view.topic_version,
        serde_json::to_vec(&view.claims).unwrap(),
        view.materials
            .iter()
            .map(|row| (row.material_id, row.excluded))
            .collect(),
    )
}

// ── What a refresh finds ───────────────────────────────────────────────────

#[tokio::test]
async fn an_unchanged_document_and_an_etag_only_change_are_up_to_date_and_write_nothing() {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    let base = w.tally();
    let answer = w.refresh(material, 1).await.unwrap();
    assert_eq!(
        answer,
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 1)
    );
    assert_eq!(w.tally(), base.plus(0, 0, 0, 1, 0));
    // The same text under another ETag is the same version.
    w.serve(DOC, V1, Some("\"v2\""));
    let answer = w.refresh(material, 1).await.unwrap();
    assert_eq!(
        answer,
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 1)
    );
    assert_eq!(w.tally(), base.plus(0, 0, 0, 2, 0));
    // So is a document served without any ETag.
    w.serve(DOC, V1, None);
    assert_eq!(
        w.refresh(material, 1).await.unwrap().outcome,
        RefreshOnlineOutcomeWire::UpToDate
    );
    assert_eq!(w.tally(), base.plus(0, 0, 0, 3, 0));
}

#[tokio::test]
async fn a_changed_document_is_one_observation_that_moves_nothing_and_repeats_record_nothing() {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    let unrelated = w.team_material().await;
    w.cite(&[(material, 1)]).await;
    w.cite(&[(unrelated, 1)]).await;
    let before = derived(&w, OWNER).await;
    let service = w.workbench();
    let detail_before = service
        .material(id(OWNER), w.topic, material, None)
        .await
        .unwrap();
    assert_eq!(detail_before.newer_body, None);

    w.serve(DOC, V2, Some("\"v2\""));
    let base = w.tally();
    let answer = w.refresh(material, 1).await.unwrap();
    assert_eq!(
        bare(answer.clone()),
        refreshed(RefreshOnlineOutcomeWire::NewerVersion, true, 1)
    );
    assert!(answer.cursor.is_some());
    assert_eq!(w.tally(), base.plus(1, 2, 1, 1, 0));
    // Exactly the observation: no cause, no advance, no invalidation.
    let events = w.events_since(base.events);
    let [DomainEvent::MaterialUpstreamChanged(observed)] = events.as_slice() else {
        panic!("expected one observation, got {events:?}");
    };
    assert_eq!(observed.material_id, material);
    assert_eq!(observed.observed_by, id(OWNER));
    assert_eq!(observed.compared_version, 1);
    assert_eq!(
        observed.connector.body_sha256,
        Some(ContentDigest::of(V2.as_bytes()))
    );
    assert_eq!(observed.connector.version, Some(ConnectorVersion::ETag));
    assert_eq!(observed.connector.issue, None);
    assert_eq!(w.text(&observed.body), V2);
    assert_eq!(
        w.text(observed.connector.revision.as_ref().expect("marker")),
        "\"v2\""
    );
    // Same topic version, claims (their review need included) and
    // availability; the unrelated material and its claim are untouched.
    assert_eq!(derived(&w, OWNER).await, before);
    // The registrant reads both versions; the version in use is unchanged.
    let view = w.view(OWNER).await;
    let row = view
        .materials
        .iter()
        .find(|row| row.material_id == material)
        .unwrap();
    assert_eq!(row.version, 1);
    let online = row.online.as_ref().unwrap();
    assert_eq!(online.sha256, Some(sha(V1)));
    assert!(online.can_refresh);
    let newer = online.newer.as_ref().expect("the newer version");
    assert_eq!(newer.version, 1);
    assert_eq!(newer.version_kind, "ETag");
    assert_eq!(newer.revision, "\"v2\"");
    assert_eq!(newer.sha256, sha(V2));
    assert_eq!(
        newer.observed_at_micros,
        observed.connector.collected_at_micros
    );
    let detail = service
        .material(id(OWNER), w.topic, material, None)
        .await
        .unwrap();
    assert_eq!(detail.body, V1);
    assert_eq!(detail.newer_body.as_deref(), Some(V2));

    // The same observation again records nothing, however often.
    for _ in 0..2 {
        let again = w.tally();
        assert_eq!(
            w.refresh(material, 1).await.unwrap(),
            refreshed(RefreshOnlineOutcomeWire::StillNewer, true, 1)
        );
        assert_eq!(w.tally(), again.plus(0, 0, 0, 1, 0));
    }
    // A change of the ETag alone on the observed text is still the same one.
    w.serve(DOC, V2, Some("\"v2-again\""));
    assert_eq!(
        w.refresh(material, 1).await.unwrap().outcome,
        RefreshOnlineOutcomeWire::StillNewer
    );
    // A further change is a new observation that replaces the pending one.
    w.serve(DOC, V3, Some("\"v3\""));
    let again = w.tally();
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::NewerVersion, true, 1)
    );
    assert_eq!(w.tally(), again.plus(1, 2, 1, 1, 0));
    let view = w.view(OWNER).await;
    let newer = view
        .materials
        .iter()
        .find(|row| row.material_id == material)
        .unwrap()
        .online
        .as_ref()
        .unwrap()
        .newer
        .clone()
        .unwrap();
    assert_eq!(newer.sha256, sha(V3));
    assert_eq!(derived(&w, OWNER).await, before);
}

#[tokio::test]
async fn an_original_that_goes_back_to_the_version_in_use_closes_the_newer_version() {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    w.serve(DOC, V2, Some("\"v2\""));
    w.refresh(material, 1).await.unwrap();
    w.serve(DOC, V1, Some("\"v1\""));
    let base = w.tally();
    let answer = w.refresh(material, 1).await.unwrap();
    assert_eq!(
        bare(answer.clone()),
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 1)
    );
    assert!(answer.cursor.is_some(), "the revert is itself recorded");
    assert_eq!(w.tally(), base.plus(1, 2, 1, 1, 0));
    let events = w.events_since(base.events);
    assert!(matches!(
        events.as_slice(),
        [DomainEvent::MaterialUpstreamChanged(e)]
            if e.connector.body_sha256 == Some(ContentDigest::of(V1.as_bytes()))
    ));
    let view = w.view(OWNER).await;
    assert!(view.materials[0].online.as_ref().unwrap().newer.is_none());
    // Nothing is left to adopt, not even what was seen before.
    let base = w.tally();
    assert_eq!(w.adopt(material, 1, &sha(V2)).await, Err(invalid(NO_NEWER)));
    assert_eq!(w.tally(), base);
}

// ── Adoption ───────────────────────────────────────────────────────────────

#[tokio::test]
async fn adopting_the_observed_version_revises_through_the_workbench_path_without_a_fetch() {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    let unrelated = w.team_material().await;
    let own_claim = w.cite(&[(material, 1)]).await;
    let other_claim = w.cite(&[(unrelated, 1)]).await;
    w.serve(DOC, V2, Some("\"v2\""));
    w.refresh(material, 1).await.unwrap();
    let before = w.view(OWNER).await;
    let base = w.tally();

    let command = w.command();
    let adopted = w
        .adopt_as(OWNER, command, material, 1, &sha(V2))
        .await
        .unwrap();
    assert_eq!(adopted.version, 2);
    assert!(!adopted.cursor.is_empty());
    // No request, no credential read; body copy, reason and marker are the
    // three content writes, in one receipt.
    assert_eq!(w.tally().fetches, base.fetches);
    assert_eq!(w.tally().reads, base.reads);
    assert_eq!(w.tally().content, base.content + 3);
    assert_eq!(w.tally().receipts, base.receipts + 1);
    let events = w.events_since(base.events);
    let Some(DomainEvent::MaterialRevised(revised)) = events.first() else {
        panic!("expected the revision first, got {events:?}");
    };
    assert_eq!((revised.version, revised.revised_by), (2, id(OWNER)));
    assert_eq!(w.text(&revised.body), V2);
    assert_eq!(w.text(&revised.reason), ADOPT_REASON);
    let connector = revised.connector.as_ref().expect("the observed source");
    assert_eq!(
        connector.body_sha256,
        Some(ContentDigest::of(V2.as_bytes()))
    );
    assert_eq!(
        w.text(connector.revision.as_ref().expect("marker")),
        "\"v2\""
    );
    // An Only-me material advances nothing in the topic and invalidates no
    // alignment.
    assert!(events.iter().all(|event| !matches!(
        event,
        DomainEvent::TopicContextAdvanced(_) | DomainEvent::AlignmentInvalidated(_)
    )));

    let after = w.view(OWNER).await;
    assert_eq!(after.topic_version, before.topic_version);
    let row = after
        .materials
        .iter()
        .find(|row| row.material_id == material)
        .unwrap();
    assert_eq!(row.version, 2);
    assert_eq!(row.source_revision, "\"v2\"");
    assert!(row.online.as_ref().unwrap().newer.is_none());
    assert_eq!(row.online.as_ref().unwrap().sha256, Some(sha(V2)));
    assert_eq!(
        row.versions.last().unwrap().reason.as_deref(),
        Some(ADOPT_REASON)
    );
    // The registrant's citing claim gets the private-revision marker; the
    // unrelated material's claim is byte for byte what it was.
    let own = after
        .claims
        .iter()
        .find(|c| c.claim_id == own_claim)
        .unwrap();
    assert_eq!(own.private_material_revisions.len(), 1);
    assert_eq!(own.private_material_revisions[0].previous_version, 1);
    assert_eq!(own.private_material_revisions[0].current_version, 2);
    assert_eq!(
        own.private_material_revisions[0].cause.kind,
        "MaterialRevised"
    );
    let claim_bytes = |view: &TopicWorkbenchWire| {
        serde_json::to_vec(
            view.claims
                .iter()
                .find(|c| c.claim_id == other_claim)
                .unwrap(),
        )
        .unwrap()
    };
    assert_eq!(claim_bytes(&after), claim_bytes(&before));
    let detail = w
        .workbench()
        .material(id(OWNER), w.topic, material, None)
        .await
        .unwrap();
    assert_eq!((detail.body.as_str(), detail.newer_body), (V2, None));

    // A lost response: the same command answers again without any write.
    let settled = w.tally();
    assert_eq!(
        w.adopt_as(OWNER, command, material, 1, &sha(V2)).await,
        Ok(adopted.clone())
    );
    assert_eq!(w.tally(), settled);
    // And the adopted version is now the one in use.
    w.serve(DOC, V2, Some("\"v2\""));
    assert_eq!(
        w.refresh(material, 2).await.unwrap(),
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 2)
    );
}

#[tokio::test]
async fn a_request_that_commits_after_adoption_read_the_observed_text_is_a_conflict_and_stores_no_body(
) {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    w.serve(DOC, V2, Some("\"v2\""));
    w.refresh(material, 1).await.unwrap();
    let batches = w.rec.batches.lock().len();
    // The request commits after the adoption read the observed text and
    // before the adoption commits; only the material stream's version fence
    // can refuse the adoption.
    w.rec.without_topic_guard.store(true, Ordering::SeqCst);
    *w.rec.before_commit.lock() = Some(deletion_request(&w.store, w.topic, material, 1).await);

    assert_eq!(
        w.adopt(material, 1, &sha(V2)).await,
        Err(WorkbenchError::Conflict)
    );

    let judged: Vec<CommitBatch> = w.rec.batches.lock()[batches..].to_vec();
    assert_eq!(judged.len(), 1, "one adoption commit was judged");
    assert!(
        judged[0].content_writes.len() >= 3,
        "the adoption carried its body, reason and marker"
    );
    for write in &judged[0].content_writes {
        assert_eq!(
            w.store.content(&write.reference),
            None,
            "no body of the refused adoption is readable"
        );
    }
    let stream = w.store.load_events(material).await.unwrap();
    assert_eq!(
        stream
            .iter()
            .filter(|recorded| matches!(recorded.event, DomainEvent::MaterialDeletionRequested(_)))
            .count(),
        1
    );
    assert!(
        !stream
            .iter()
            .any(|recorded| matches!(recorded.event, DomainEvent::MaterialRevised(_))),
        "the adoption recorded no revision"
    );
}

#[tokio::test]
async fn adoption_refuses_without_writing_when_it_is_not_what_the_registrant_reviewed() {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    let nothing = w.tally();
    // No observation.
    assert_eq!(w.adopt(material, 1, &sha(V2)).await, Err(invalid(NO_NEWER)));
    assert_eq!(w.tally(), nothing);
    w.serve(DOC, V2, Some("\"v2\""));
    w.refresh(material, 1).await.unwrap();
    let base = w.tally();
    // Not a digest, and the digest of something else.
    for reviewed in ["not-a-digest".to_owned(), sha(V3), sha(V2).to_uppercase()] {
        assert_eq!(w.adopt(material, 1, &reviewed).await, Err(invalid(STALE)));
    }
    // The right text, a version that is not the one in use.
    assert_eq!(
        w.adopt(material, 2, &sha(V2)).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        w.adopt(material, 0, &sha(V2)).await,
        Err(invalid(MessageCodeWire::OnlineMaterialUnavailable))
    );
    assert_eq!(w.tally(), base);

    // While the registrant's own access is lost, there is nothing to adopt
    // from; once it is restored the same observation can be.
    w.stub.script(DOC, failed(ConnectorIssue::NotFound));
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::AccessLost, true, 1)
    );
    let lost = w.tally();
    assert_eq!(
        w.adopt(material, 1, &sha(V2)).await,
        Err(invalid(UNAVAILABLE_TO_YOU))
    );
    assert_eq!(w.tally(), lost);
    w.serve(DOC, V2, Some("\"v2\""));
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::AccessRestored, true, 1)
    );
    assert_eq!(w.adopt(material, 1, &sha(V2)).await.unwrap().version, 2);
}

#[tokio::test]
async fn a_withdrawn_material_is_refused_and_a_shared_one_can_be_refreshed_but_not_adopted() {
    let w = World::new().await;
    let shared = w.register(DOC, V1).await;
    let withdrawn = w.register(SECOND_DOC, V1).await;
    w.share(shared, MEMBER).await;
    w.serve(DOC, V2, Some("\"v2\""));
    let base = w.tally();
    assert_eq!(
        bare(w.refresh(shared, 1).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::NewerVersion, true, 1),
        "refreshing is allowed while shared"
    );
    let observed = w.tally();
    assert_eq!(observed, base.plus(1, 2, 1, 1, 0));
    assert_eq!(
        w.adopt(shared, 1, &sha(V2)).await,
        Err(invalid(SHARED)),
        "the existing revision rule"
    );
    assert_eq!(w.tally(), observed);

    w.withdraw(withdrawn).await;
    let base = w.tally();
    assert_eq!(w.refresh(withdrawn, 1).await, Err(invalid(WITHDRAWN)));
    assert_eq!(
        w.adopt(withdrawn, 1, &sha(V2)).await,
        Err(invalid(WITHDRAWN))
    );
    assert_eq!(w.tally(), base);
}

// ── Access loss and restoration ────────────────────────────────────────────

#[tokio::test]
async fn a_denial_or_missing_document_records_the_registrants_loss_once_and_a_success_closes_it() {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    w.cite(&[(material, 1)]).await;
    w.stub.script(DOC, failed(ConnectorIssue::NotFound));
    let base = w.tally();
    let answer = w.refresh(material, 1).await.unwrap();
    assert_eq!(
        bare(answer.clone()),
        refreshed(RefreshOnlineOutcomeWire::AccessLost, false, 1)
    );
    assert!(answer.cursor.is_some());
    assert_eq!(w.tally(), base.plus(1, 1, 1, 1, 0));
    let events = w.events_since(base.events);
    let Some(DomainEvent::MaterialAccessLost(lost)) = events.first() else {
        panic!("expected the loss first, got {events:?}");
    };
    assert_eq!((lost.reported_by, lost.material_id), (id(OWNER), material));
    assert_eq!(w.text(&lost.reason), LOST_REASON);
    let view = w.view(OWNER).await;
    let row = &view.materials[0];
    assert!(row.excluded, "unavailable material is out of evidence");
    assert_eq!(row.access_losses.len(), 1);
    assert_eq!(row.access_losses[0].reason, LOST_REASON);
    assert!(row.online.as_ref().unwrap().can_refresh, "it can recover");

    // 401/403 and 404/410 are not told apart, and a second loss is nothing.
    w.stub.script(DOC, failed(ConnectorIssue::AccessDenied));
    let again = w.tally();
    assert_eq!(
        w.refresh(material, 1).await.unwrap(),
        refreshed(RefreshOnlineOutcomeWire::StillUnavailable, false, 1)
    );
    assert_eq!(w.tally(), again.plus(0, 0, 0, 1, 0));

    // A success closes the registrant's loss and writes only that.
    w.serve(DOC, V1, Some("\"v1\""));
    let base = w.tally();
    let answer = w.refresh(material, 1).await.unwrap();
    assert_eq!(
        bare(answer.clone()),
        refreshed(RefreshOnlineOutcomeWire::AccessRestored, false, 1)
    );
    assert!(answer.cursor.is_some());
    assert_eq!(w.tally(), base.plus(1, 0, 1, 1, 0));
    assert!(matches!(
        w.events_since(base.events).as_slice(),
        [DomainEvent::MaterialAccessRestored(e)] if e.restored_by == id(OWNER)
    ));
    let view = w.view(OWNER).await;
    let row = &view.materials[0];
    assert!(!row.excluded);
    assert!(row.access_losses.is_empty());
    let online = row.online.as_ref().unwrap();
    assert_eq!(online.access_restored.len(), 1);
    assert_eq!(online.access_restored[0].reason, RESTORED_LINE);
    assert_eq!(online.access_restored[0].changed_by, "owner");

    // Losing it again is a new loss, and the restoration line goes.
    w.stub.script(DOC, failed(ConnectorIssue::NotFound));
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()).outcome,
        RefreshOnlineOutcomeWire::AccessLost
    );
    let view = w.view(OWNER).await;
    assert_eq!(view.materials[0].access_losses.len(), 1);
    assert!(view.materials[0]
        .online
        .as_ref()
        .unwrap()
        .access_restored
        .is_empty());

    // Restored with a changed document: restoration first, then the
    // observation, in one commit.
    w.serve(DOC, V3, Some("\"v3\""));
    let base = w.tally();
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::AccessRestored, true, 1)
    );
    assert_eq!(w.tally(), base.plus(2, 2, 1, 1, 0));
    assert!(matches!(
        w.events_since(base.events).as_slice(),
        [
            DomainEvent::MaterialAccessRestored(_),
            DomainEvent::MaterialUpstreamChanged(e),
        ] if e.connector.body_sha256 == Some(ContentDigest::of(V3.as_bytes()))
    ));
}

#[tokio::test]
async fn a_restoration_closes_only_the_registrants_own_loss() {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    w.share(material, MEMBER).await;
    w.stub.script(DOC, failed(ConnectorIssue::NotFound));
    w.refresh(material, 1).await.unwrap();
    // The recipient also reports the location as lost.
    w.execute(
        MEMBER,
        WorkbenchActionWire::ReportMaterialAccessLost {
            material_id: material,
            reason: "Cannot open it".into(),
        },
    )
    .await
    .unwrap();
    w.serve(DOC, V1, Some("\"v1\""));
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()).outcome,
        RefreshOnlineOutcomeWire::AccessRestored
    );
    for who in [OWNER, MEMBER] {
        let view = w.view(who).await;
        let row = &view.materials[0];
        assert!(row.excluded, "the other report keeps it unavailable");
        assert_eq!(row.access_losses.len(), 1);
        assert_eq!(row.access_losses[0].changed_by, "mina");
        // Recipients see the same restoration line, handles only.
        assert_eq!(row.online.as_ref().unwrap().access_restored.len(), 1);
    }
}

#[tokio::test]
async fn a_report_by_someone_else_alone_is_not_the_registrants_loss() {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    w.share(material, MEMBER).await;
    w.execute(
        MEMBER,
        WorkbenchActionWire::ReportMaterialAccessLost {
            material_id: material,
            reason: "Cannot open it".into(),
        },
    )
    .await
    .unwrap();
    let base = w.tally();
    assert_eq!(
        w.refresh(material, 1).await.unwrap(),
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 1)
    );
    assert_eq!(w.tally(), base.plus(0, 0, 0, 1, 0));
    assert!(w.view(OWNER).await.materials[0].excluded);
}

#[tokio::test]
async fn a_denial_is_a_loss_only_after_the_credential_rotation_retry() {
    let w = World::new().await;
    w.stub.set_secret(FILE, "tok-a");
    w.stub.accept_only(&["tok-a"]);
    let material = w.register(AUTH_DOC, V1).await;
    // The operator rotates the secret while the first request is in flight:
    // the denial is retried once with the new value and succeeds.
    w.stub.accept_only(&["tok-b"]);
    let stub = w.stub.clone();
    on_first_fetch(
        &w,
        Box::new(move || {
            stub.set_secret(FILE, "tok-b");
            Box::pin(async {})
        }),
    );
    let base = w.tally();
    assert_eq!(
        w.refresh(material, 1).await.unwrap(),
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 1)
    );
    assert_eq!(w.tally(), base.plus(0, 0, 0, 2, 2));
    // An unchanged secret that is still refused is the denial of the source.
    w.stub.accept_only(&["tok-c"]);
    let base = w.tally();
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()).outcome,
        RefreshOnlineOutcomeWire::AccessLost
    );
    assert_eq!(w.tally(), base.plus(1, 1, 1, 1, 2));
    // A missing secret file is not an observation of the source at all.
    let after_loss = w.tally();
    w.stub.remove_secret(FILE);
    assert_eq!(
        w.refresh(material, 1).await.unwrap(),
        RefreshOnlineMaterialWire {
            reason: Some(ConnectorIssue::CredentialsMissing.describe().into()),
            ..refreshed(RefreshOnlineOutcomeWire::Unchanged, false, 1)
        }
    );
    assert_eq!(w.tally(), after_loss.plus(0, 0, 0, 0, 1));
}

// ── What is not an observation ─────────────────────────────────────────────

#[tokio::test]
async fn transient_failures_answer_with_a_closed_reason_and_change_nothing() {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    w.serve(DOC, V2, Some("\"v2\""));
    w.refresh(material, 1).await.unwrap();
    for issue in [
        ConnectorIssue::TimedOut,
        ConnectorIssue::TooLarge,
        ConnectorIssue::UnsupportedFormat,
        ConnectorIssue::ProviderError,
        ConnectorIssue::RateLimited,
        ConnectorIssue::InvalidResponse,
    ] {
        w.stub.script(DOC, failed(issue));
        let base = w.tally();
        let answer = w.refresh(material, 1).await.unwrap();
        assert_eq!(
            answer,
            RefreshOnlineMaterialWire {
                reason: Some(issue.describe().into()),
                ..refreshed(RefreshOnlineOutcomeWire::Unchanged, true, 1)
            },
            "{issue:?}"
        );
        assert_eq!(w.tally(), base.plus(0, 0, 0, 1, 0), "{issue:?}");
        assert_eq!(
            online_could_not_refresh(issue.describe()),
            format!(
                "Could not refresh: {}. Nothing was changed.",
                issue.describe()
            )
        );
    }
    // Nothing the earlier observation or the version in use said changed.
    let view = w.view(OWNER).await;
    let row = &view.materials[0];
    assert!(!row.excluded && row.access_losses.is_empty());
    assert_eq!(
        row.online.as_ref().unwrap().newer.as_ref().unwrap().sha256,
        sha(V2)
    );
}

#[tokio::test]
async fn a_connection_gone_from_the_configuration_and_an_address_outside_it_fetch_nothing() {
    for (config, expects_unchanged) in [(NO_PLAIN_CONFIG, true), (ELSEWHERE_CONFIG, false)] {
        let w = World::with(config).await;
        let material = id(0x5EED);
        seed_connector_material(
            w.store.as_ref(),
            w.store.as_ref(),
            w.topic,
            material,
            id(OWNER),
            "Seeded",
            V1,
        )
        .await;
        let base = w.tally();
        let result = w.refresh(material, 1).await;
        if expects_unchanged {
            assert_eq!(
                result.unwrap(),
                RefreshOnlineMaterialWire {
                    reason: Some(ConnectorIssue::ConnectionNotConfigured.describe().into()),
                    ..refreshed(RefreshOnlineOutcomeWire::Unchanged, false, 1)
                }
            );
        } else {
            assert!(
                matches!(result, Err(WorkbenchError::Invalid(_))),
                "{result:?}"
            );
        }
        assert_eq!(w.tally(), base, "no request, no write");
    }
}

#[tokio::test]
async fn refusals_come_before_any_request_and_never_write() {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    let unconfirmed = w.register_unconfirmed(SECOND_DOC).await;
    let team = w.team_material().await;
    let base = w.tally();
    // An unconfirmed current version is Import again's.
    assert_eq!(w.refresh(unconfirmed, 1).await, Err(invalid(UNCONFIRMED)));
    // A pasted material has no source.
    assert_eq!(w.refresh(team, 1).await, Err(invalid(NO_SOURCE)));
    // Version expectations.
    assert_eq!(w.refresh(material, 2).await, Err(WorkbenchError::Conflict));
    assert_eq!(
        w.refresh(material, 0).await,
        Err(invalid(MessageCodeWire::OnlineMaterialUnavailable))
    );
    // Not visible (another member's unshared material), not there, not a
    // member, not a topic.
    assert_eq!(
        w.refresh_as(MEMBER, w.command(), material, 1).await,
        Err(invalid(MessageCodeWire::OnlineMaterialUnavailable))
    );
    assert_eq!(
        w.refresh(id(0xDEAD), 1).await,
        Err(invalid(MessageCodeWire::OnlineMaterialUnavailable))
    );
    assert_eq!(
        w.refresh_as(OUTSIDER, w.command(), material, 1).await,
        Err(WorkbenchError::NotFound)
    );
    let missing_topic = RefreshOnlineMaterialRequestWire {
        topic_id: id(0xBAD),
        ..w.refresh_request(w.command(), material, 1)
    };
    assert_eq!(
        refresh_online_material(&w.ports(), &human(OWNER), missing_topic).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        w.adopt_as(OUTSIDER, w.command(), material, 1, &sha(V2))
            .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.tally(), base);

    // Revoked before the request: the 11.4 sentence, no request.
    w.revoke_scope().await;
    let base = w.tally();
    assert_eq!(w.refresh(material, 1).await, Err(invalid(SCOPE_REVOKED)));
    assert_eq!(
        w.adopt(material, 1, &sha(V2)).await,
        Err(invalid(SCOPE_REVOKED))
    );
    assert_eq!(w.tally(), base);
}

#[tokio::test]
async fn a_change_while_the_document_is_fetched_is_a_conflict_with_nothing_written() {
    // A revoked grant.
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    w.serve(DOC, V2, Some("\"v2\""));
    let (store, topic, grant) = (w.store.clone(), w.topic, w.grant);
    on_first_fetch(
        &w,
        Box::new(move || {
            let store = store.clone();
            Box::pin(async move { revoke(&store, topic, grant).await })
        }),
    );
    let base = w.tally();
    assert_eq!(w.refresh(material, 1).await, Err(WorkbenchError::Conflict));
    assert_eq!(w.tally().events, base.events + 1, "only the revocation");

    // A loss races a revocation the same way.
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    w.stub.script(DOC, failed(ConnectorIssue::NotFound));
    let (store, topic, grant) = (w.store.clone(), w.topic, w.grant);
    on_first_fetch(
        &w,
        Box::new(move || {
            let store = store.clone();
            Box::pin(async move { revoke(&store, topic, grant).await })
        }),
    );
    let base = w.tally();
    assert_eq!(w.refresh(material, 1).await, Err(WorkbenchError::Conflict));
    assert_eq!(w.tally().events, base.events + 1);

    // A member removed from the topic.
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    w.serve(DOC, V2, Some("\"v2\""));
    let store = w.store.clone();
    let topic = w.topic;
    on_first_fetch(
        &w,
        Box::new(move || {
            let store = store.clone();
            Box::pin(async move {
                handle_membership(
                    store.as_ref(),
                    store.clone(),
                    &FakeId::new(9_000_000, 9_000),
                    &FakeClock::new(NOW_MS),
                    &human(OWNER),
                    MembershipRequest {
                        command_id: id(0xC0DE_F000),
                        topic_id: topic,
                        member_id: id(MEMBER),
                        action: MembershipAction::Remove,
                    },
                )
                .await
                .expect("remove");
            })
        }),
    );
    let base = w.tally();
    assert_eq!(w.refresh(material, 1).await, Err(WorkbenchError::Conflict));
    assert!(!w
        .events_since(base.events)
        .iter()
        .any(|event| matches!(event, DomainEvent::MaterialUpstreamChanged(_))));

    // A withdrawal of the same material.
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    w.serve(DOC, V2, Some("\"v2\""));
    let store = w.store.clone();
    let topic = w.topic;
    on_first_fetch(
        &w,
        Box::new(move || {
            let store = store.clone();
            Box::pin(async move {
                handle_workbench(
                    WorkbenchCommandPorts {
                        commit: store.as_ref(),
                        reads: store.clone(),
                        access: store.clone(),
                        blobs: &MemoryBlobStore::new(),
                        content_store: store.as_ref(),
                        extraction: &StubExtractionPort::new(),
                        ids: &FakeId::new(9_100_000, 9_100),
                        clock: &FakeClock::new(NOW_MS),
                    },
                    &human(OWNER),
                    WorkbenchCommandWire {
                        command_id: id(0xC0DE_F001),
                        topic_id: topic,
                        action: WorkbenchActionWire::WithdrawMaterial {
                            material_id: material,
                            reason: "Withdrawn meanwhile".into(),
                        },
                    },
                )
                .await
                .expect("withdraw");
            })
        }),
    );
    let base = w.tally();
    assert_eq!(w.refresh(material, 1).await, Err(WorkbenchError::Conflict));
    assert!(!w
        .events_since(base.events)
        .iter()
        .any(|event| matches!(event, DomainEvent::MaterialUpstreamChanged(_))));
}

// ── Retries and replay ─────────────────────────────────────────────────────

#[tokio::test]
async fn a_replay_is_served_after_authorization_with_no_request_and_only_events_leave_a_receipt() {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    let member_material = w.register_as(MEMBER, SECOND_DOC, V1).await;
    w.serve(DOC, V2, Some("\"v2\""));
    let command = w.command();
    let first = w.refresh_as(OWNER, command, material, 1).await.unwrap();
    let settled = w.tally();
    // A lost response: the same request answers the same, with no request
    // and no write.
    assert_eq!(
        w.refresh_as(OWNER, command, material, 1).await,
        Ok(first.clone())
    );
    assert_eq!(w.tally(), settled);
    // The same key for another request is not a replay.
    assert_eq!(
        w.refresh_as(OWNER, command, material, 2).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(w.tally(), settled);
    // An outcome without events leaves no receipt: the same command is a
    // new attempt that fetches again.
    let quiet = w.command();
    for attempt in 1..=2 {
        assert_eq!(
            w.refresh_as(OWNER, quiet, material, 1)
                .await
                .unwrap()
                .outcome,
            RefreshOnlineOutcomeWire::StillNewer
        );
        assert_eq!(w.tally().fetches, settled.fetches + attempt);
    }
    assert_eq!(w.tally().receipts, settled.receipts);

    // A removed member's replay is `not found`, never the old answer.
    w.serve(SECOND_DOC, V2, Some("\"v2\""));
    let theirs = w.command();
    w.refresh_as(MEMBER, theirs, member_material, 1)
        .await
        .unwrap();
    w.membership(MEMBER, MembershipAction::Remove).await;
    let fetches = w.tally().fetches;
    assert_eq!(
        w.refresh_as(MEMBER, theirs, member_material, 1).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.tally().fetches, fetches);
}

// ── Nothing of the newer version leaves the registrant ─────────────────────

#[tokio::test]
async fn the_newer_version_is_the_registrants_alone_even_when_the_material_is_shared() {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    w.share(material, MEMBER).await;
    w.serve(DOC, V2, Some("\"v2\""));
    let base = w.tally();
    w.refresh(material, 1).await.unwrap();

    // The registrant's own read has it, as a positive control.
    let owner = serde_json::to_string(&w.view(OWNER).await.materials).unwrap();
    assert!(owner.contains("\"newer\""), "{owner}");

    // The recipient reads the version in use and nothing of the other.
    let member_view = w.view(MEMBER).await;
    let row = member_view
        .materials
        .iter()
        .find(|row| row.material_id == material)
        .expect("shared with the recipient");
    assert!(!row.online.as_ref().unwrap().can_refresh);
    let detail = w
        .workbench()
        .material(id(MEMBER), w.topic, material, None)
        .await
        .unwrap();
    assert_eq!(detail.body, V1);
    let received =
        serde_json::to_string(&w.sharing().received(id(MEMBER), w.topic).await.unwrap()).unwrap();
    let surfaces = [
        serde_json::to_string(&member_view).unwrap(),
        serde_json::to_string(&detail).unwrap(),
        received.clone(),
    ];
    assert!(received.contains("version one"), "positive control");
    for surface in &surfaces {
        for hidden in [
            "\"newer\"",
            "newer_body",
            "version two",
            "v2",
            sha(V2).as_str(),
        ] {
            assert!(!surface.contains(hidden), "{hidden} in {surface}");
        }
    }

    // And the recipient cannot act on it.
    let before = w.tally();
    let refused = w.refresh_as(MEMBER, w.command(), material, 1).await;
    assert_eq!(refused, Err(invalid(NOT_REGISTRANT_REFRESH)));
    let refused = w.adopt_as(MEMBER, w.command(), material, 1, &sha(V2)).await;
    assert_eq!(refused, Err(invalid(NOT_REGISTRANT_ADOPT)));
    let leaked = format!("{refused:?}");
    assert!(!leaked.contains("version two") && !leaked.contains(&sha(V2)));
    assert_eq!(w.tally(), before);
    assert_eq!(w.tally().events, base.events + 1);
}

#[tokio::test]
async fn a_seeded_confirmed_material_refreshes_from_its_recorded_address() {
    let w = World::new().await;
    let material = id(0x5EED_0002);
    seed_connector_material(
        w.store.as_ref(),
        w.store.as_ref(),
        w.topic,
        material,
        id(OWNER),
        "Seeded",
        V1,
    )
    .await;
    // The seeded copy is a confirmed, in-scope material: a refresh of its
    // recorded address reaches the stub, whose document is the same text.
    w.serve(
        "http://connector-fake:8090/docs/tracer.md",
        V1,
        Some("\"v1\""),
    );
    assert_eq!(
        w.refresh(material, 1).await.unwrap(),
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 1)
    );
}

#[tokio::test]
async fn a_branch_git_material_offers_a_refresh_and_only_its_registrant_may_use_it() {
    let w = World::new().await;
    let git = id(0x5EED_0003);
    seed_git_material(
        w.store.as_ref(),
        w.store.as_ref(),
        w.topic,
        git,
        id(OWNER),
        "Guide",
        V1,
    )
    .await;
    let read = w.view(OWNER).await;
    let wire = read
        .materials
        .iter()
        .find(|material| material.material_id == git)
        .and_then(|material| material.online.as_ref())
        .expect("the Git material with its online source");
    assert!(wire.can_refresh, "a document registered on a branch");
    assert!(wire.git.is_some());

    // The seeded connection is not in this world's configuration: the
    // registrant gets the closed reason with no port call, and nothing is
    // pending to adopt.
    let base = w.tally();
    assert_eq!(
        w.refresh(git, 1).await,
        Ok(RefreshOnlineMaterialWire {
            reason: Some(ConnectorIssue::ConnectionNotConfigured.describe().into()),
            ..refreshed(RefreshOnlineOutcomeWire::Unchanged, false, 1)
        })
    );
    assert_eq!(w.adopt(git, 1, &sha(V2)).await, Err(invalid(NO_NEWER)));
    assert_eq!(w.tally(), base, "no event, content, receipt, fetch or read");
    // Another member who cannot see it, and a stranger, get the answers they
    // get for any material.
    assert_eq!(
        w.refresh_as(MEMBER, w.command(), git, 1).await,
        Err(invalid(MessageCodeWire::OnlineMaterialUnavailable))
    );
    assert_eq!(
        w.refresh_as(OUTSIDER, w.command(), git, 1).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.tally(), base);
}

// ── Results without events describe a state the caller can still see ───────

type Race = Arc<dyn Fn() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// Runs `act` inside the fetch with the given ordinal, counted from the call
/// that installs the hook (0 is the next fetch).
fn on_fetch_number(world: &World, number: usize, act: Race) {
    let calls = Arc::new(AtomicUsize::new(0));
    world.stub.on_fetch(Box::new(move || {
        let pending = (calls.fetch_add(1, Ordering::SeqCst) == number).then(|| act());
        Box::pin(async move {
            if let Some(pending) = pending {
                pending.await;
            }
        }) as Pin<Box<dyn Future<Output = ()> + Send>>
    }));
}

#[derive(Clone, Copy, Debug)]
enum Change {
    MemberRemoved,
    ScopeRevoked,
    Withdrawn,
}

fn change_during_fetch(w: &World, change: Change, material: Uuid) -> Race {
    let (store, topic, grant) = (w.store.clone(), w.topic, w.grant);
    Arc::new(move || {
        let store = store.clone();
        Box::pin(async move {
            match change {
                Change::ScopeRevoked => revoke(&store, topic, grant).await,
                Change::MemberRemoved => {
                    handle_membership(
                        store.as_ref(),
                        store.clone(),
                        &FakeId::new(9_000_000, 9_000),
                        &FakeClock::new(NOW_MS),
                        &human(OWNER),
                        MembershipRequest {
                            command_id: id(0xC0DE_F000),
                            topic_id: topic,
                            member_id: id(MEMBER),
                            action: MembershipAction::Remove,
                        },
                    )
                    .await
                    .expect("remove");
                }
                Change::Withdrawn => {
                    handle_workbench(
                        WorkbenchCommandPorts {
                            commit: store.as_ref(),
                            reads: store.clone(),
                            access: store.clone(),
                            blobs: &MemoryBlobStore::new(),
                            content_store: store.as_ref(),
                            extraction: &StubExtractionPort::new(),
                            ids: &FakeId::new(9_100_000, 9_100),
                            clock: &FakeClock::new(NOW_MS),
                        },
                        &human(OWNER),
                        WorkbenchCommandWire {
                            command_id: id(0xC0DE_F001),
                            topic_id: topic,
                            action: WorkbenchActionWire::WithdrawMaterial {
                                material_id: material,
                                reason: "Withdrawn meanwhile".into(),
                            },
                        },
                    )
                    .await
                    .expect("withdraw");
                }
            }
        })
    })
}

/// Leaves the material in the state whose refresh answers without events;
/// the answer the next refresh gives is what `eventless_answer` returns.
async fn prepare_eventless(w: &World, scenario: usize) -> Uuid {
    let material = w.register(DOC, V1).await;
    match scenario {
        0 => {}
        1 => {
            w.serve(DOC, V2, Some("\"v2\""));
            w.refresh(material, 1).await.unwrap();
        }
        2 => {
            w.stub.script(DOC, failed(ConnectorIssue::NotFound));
            w.refresh(material, 1).await.unwrap();
        }
        _ => w.stub.script(DOC, failed(ConnectorIssue::TimedOut)),
    }
    material
}

fn eventless_answer(scenario: usize) -> RefreshOnlineOutcomeWire {
    match scenario {
        0 => RefreshOnlineOutcomeWire::UpToDate,
        1 => RefreshOnlineOutcomeWire::StillNewer,
        2 => RefreshOnlineOutcomeWire::StillUnavailable,
        _ => RefreshOnlineOutcomeWire::Unchanged,
    }
}

#[tokio::test]
async fn an_answer_without_events_is_a_conflict_when_what_it_describes_changed_during_the_fetch() {
    for scenario in 0..4 {
        // Positive control: undisturbed, the same refresh answers.
        let w = World::new().await;
        let material = prepare_eventless(&w, scenario).await;
        let answer = w.refresh(material, 1).await.unwrap();
        assert_eq!(answer.outcome, eventless_answer(scenario), "{scenario}");

        for change in [
            Change::MemberRemoved,
            Change::ScopeRevoked,
            Change::Withdrawn,
        ] {
            let w = World::new().await;
            let material = prepare_eventless(&w, scenario).await;
            on_fetch_number(&w, 0, change_during_fetch(&w, change, material));
            let base = w.tally();
            assert_eq!(
                w.refresh(material, 1).await,
                Err(WorkbenchError::Conflict),
                "{scenario} {change:?}"
            );
            assert_eq!(w.tally().receipts, base.receipts, "{scenario} {change:?}");
            assert!(
                !w.events_since(base.events).iter().any(|event| matches!(
                    event,
                    DomainEvent::MaterialUpstreamChanged(_)
                        | DomainEvent::MaterialAccessLost(_)
                        | DomainEvent::MaterialAccessRestored(_)
                )),
                "{scenario} {change:?}"
            );
        }
    }
}

#[tokio::test]
async fn an_observation_under_a_revoked_grant_is_replaced_by_one_under_a_grant_that_still_allows_it(
) {
    let w = World::new().await;
    let material = w.register(DOC, V1).await;
    let narrow = seed_connector_scope(
        w.store.as_ref(),
        w.store.as_ref(),
        w.topic,
        "fake-docs",
        "http://connector-fake:8090",
        "/docs/",
    )
    .await;
    w.serve(DOC, V2, Some("\"v2\""));
    assert_eq!(
        w.refresh(material, 1).await.unwrap().outcome,
        RefreshOnlineOutcomeWire::NewerVersion
    );
    // Under a live grant the same text is only still waiting.
    assert_eq!(
        w.refresh(material, 1).await.unwrap().outcome,
        RefreshOnlineOutcomeWire::StillNewer
    );

    revoke(&w.store, w.topic, narrow).await;
    let base = w.tally();
    assert_eq!(
        w.refresh(material, 1).await.unwrap().outcome,
        RefreshOnlineOutcomeWire::NewerVersion
    );
    let observed: Vec<_> = w
        .events_since(base.events)
        .into_iter()
        .filter_map(|event| match event {
            DomainEvent::MaterialUpstreamChanged(observation) => Some(observation),
            _ => None,
        })
        .collect();
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].connector.grant, Some(w.grant));
    w.adopt(material, 1, &sha(V2))
        .await
        .expect("adopt the observation under the grant that remains");
}
