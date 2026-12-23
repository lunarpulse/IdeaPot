// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Connector failures and the unconfirmed record (epic 11 entry 2) against
//! the in-memory ledger and the stub fetch port: every issue as one fixed
//! sentence, policy and input refusals that are never issues, the explicit
//! unconfirmed registration and its replay, `Import again` (authorization
//! before replay, one snapshot, an independent digest oracle, failure and
//! connection changes writing nothing), the shared admission limits (refused
//! at once, before any fetch, counted by granted starts) and provider text
//! reaching no ledger, content, receipt, response, log or span.

use ideapot_wire::ConnectorIssueWire;
use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use std::future::Future;
use std::pin::Pin;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::input_budget::{input_budget, ConnectorBudget};
use ideapot_application::{
    canonicalize,
    connectors_config::ConnectorsConfig,
    handle_membership, handle_open_topic, handle_workbench, import_online_material_again,
    preview_online_material, register_online_material,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        connector_stub::{seed_connector_scope, StubConnectorFetch},
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        log_capture::LogCapture,
    },
    AccessReadPort, Actor, ActorKind, CommandExecutionGuard, CommitBatch, CommitPort,
    CommitReceipt, ConnectorAdmission, ConnectorIssue, ConnectorKind, ConnectorPorts,
    ConnectorSource, ConnectorVersion, ContentRef, ContentWrite, DomainEvent,
    ExpectedStreamVersion, FetchedBody, IdPort, IdempotencyKey, IdempotencyRecord,
    LedgerReaderPort, MaterialAudience, MaterialRegistered, MaterialRevised, MembershipAction,
    MembershipRequest, OnlineFormat, OpenTopicRequest, PortError, Principal, RecordedDomainEvent,
    SourceBoundary, TopicAccessSnapshot, TopicWorkbenchService, Uuid, WebFetchOutcome,
    WorkbenchError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    connector::{
        ImportOnlineMaterialAgainRequestWire, ImportOnlineMaterialAgainWire,
        ImportOnlineOutcomeWire, OnlineExpectationWire, OnlineMaterialPreviewRequestWire,
        OnlineMaterialPreviewWire, OnlineMaterialReceiptWire, OnlineMaterialRegisterWire,
    },
    workbench::{MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire},
};
use parking_lot::Mutex;
use tokio::sync::Semaphore;

const OWNER: u128 = 1;
const OBSERVER: u128 = 2;
const THIRD: u128 = 3;
const OUTSIDER: u128 = 99;
const NOW_MS: i64 = 1_700_000_000_000;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "auth": {"scheme": "none"}, "origins": ["http://connector-fake:8090"] },
  { "id": "fake-public", "kind": "web", "label": "Fake public web", "boundary": "public_web",
    "network": "public", "auth": {"scheme": "none"}, "origins": ["http://public-web.connector-fake.test:8090"] } ] }"#;

/// `fake-docs` is gone; `fake-public` remains.
const CONFIG_WITHOUT_DOCS: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-public", "kind": "web", "label": "Fake public web", "boundary": "public_web",
    "network": "public", "auth": {"scheme": "none"}, "origins": ["http://public-web.connector-fake.test:8090"] } ] }"#;

/// `fake-docs` now allows another origin only.
const CONFIG_MOVED: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "auth": {"scheme": "none"}, "origins": ["http://moved.connector-fake:8090"] } ] }"#;

const DOC: &str = "http://connector-fake:8090/docs/tracer.md";
const OTHER: &str = "http://connector-fake:8090/docs/other.md";
const PUBLIC_DOC: &str = "http://public-web.connector-fake.test:8090/docs/page.md";
const RAW_BODY: &[u8] = b"\xef\xbb\xbf# Tracer\r\nSecond line\r\n";
/// `RAW_BODY` normalized: BOM removed, `\r\n` to `\n`.
const STORED_BODY: &str = "# Tracer\nSecond line\n";
const ETAG: &str = "\"tracer-v1\"";
const MARKER: &str = "PROVIDER-SECRET-MARKER-31337";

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

/// SHA-256 hex computed here, independent of the application's digest code.
fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn fetched(address: &str, bytes: &[u8], etag: Option<&str>) -> WebFetchOutcome {
    WebFetchOutcome::Fetched(FetchedBody {
        final_address: address.into(),
        format: OnlineFormat::Markdown,
        bytes: bytes.to_vec(),
        etag: etag.map(str::to_owned),
    })
}

fn failed(issue: ConnectorIssue) -> WebFetchOutcome {
    WebFetchOutcome::Failed(issue)
}

/// The wire name of an issue a refusal carries, written out independently of
/// the service's mapping.
fn issue_wire(issue: ConnectorIssue) -> ConnectorIssueWire {
    match issue {
        ConnectorIssue::TimedOut => ConnectorIssueWire::TimedOut,
        ConnectorIssue::TooLarge => ConnectorIssueWire::TooLarge,
        ConnectorIssue::UnsupportedFormat => ConnectorIssueWire::UnsupportedFormat,
        ConnectorIssue::AccessDenied => ConnectorIssueWire::AccessDenied,
        ConnectorIssue::NotFound => ConnectorIssueWire::NotFound,
        ConnectorIssue::ProviderError => ConnectorIssueWire::ProviderError,
        ConnectorIssue::RateLimited => ConnectorIssueWire::RateLimited,
        ConnectorIssue::InvalidResponse => ConnectorIssueWire::InvalidResponse,
        ConnectorIssue::ConnectionNotConfigured => ConnectorIssueWire::ConnectionNotConfigured,
        ConnectorIssue::CredentialsMissing => ConnectorIssueWire::CredentialsMissing,
        ConnectorIssue::NotAFile => ConnectorIssueWire::NotAFile,
        ConnectorIssue::LfsPointer => ConnectorIssueWire::LfsPointer,
        ConnectorIssue::DirectConversation => ConnectorIssueWire::DirectConversation,
    }
}

/// The fixed sentence of each issue, written out here independently of
/// `ConnectorIssue::describe`.
fn sentence(issue: ConnectorIssue) -> &'static str {
    match issue {
        ConnectorIssue::TimedOut => "The source did not answer in time",
        ConnectorIssue::TooLarge => "The document exceeds the size limit",
        ConnectorIssue::UnsupportedFormat => "The document is not plain text or Markdown",
        ConnectorIssue::AccessDenied => "The source denied access",
        ConnectorIssue::NotFound => "The source has no document at this address",
        ConnectorIssue::ProviderError => "The source could not be reached or reported an error",
        ConnectorIssue::RateLimited => "The source asked to slow down",
        ConnectorIssue::InvalidResponse => "The source sent a response that could not be read",
        ConnectorIssue::ConnectionNotConfigured => "The connection is not configured",
        ConnectorIssue::CredentialsMissing => "The connection has no usable credentials",
        ConnectorIssue::NotAFile => {
            "The path is not a regular file (a directory, symbolic link or submodule)"
        }
        ConnectorIssue::LfsPointer => "The document is stored in Git LFS, which is not supported",
        ConnectorIssue::DirectConversation => "The conversation is a direct message",
    }
}

/// Delegates to the store, counting every port call and each workbench
/// snapshot, and keeping each committed batch.
struct Recording {
    store: Arc<MemoryCommitPort>,
    calls: AtomicUsize,
    snapshots: AtomicUsize,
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
        self.calls.fetch_add(1, Ordering::SeqCst);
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
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, mut batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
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
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        self.store.workbench_snapshot(topic_id).await
    }
}

#[async_trait]
impl AccessReadPort for Recording {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshots(principal).await
    }
}

/// Limits no test of the failure sentences can reach.
fn wide() -> ConnectorBudget {
    ConnectorBudget {
        max_concurrent: 64,
        max_concurrent_per_connection: 64,
        max_concurrent_per_member: 64,
        member_fetches_per_window: 10_000,
        member_window_ms: 60_000,
    }
}

/// A gate every fetch waits at until the test releases it.
struct Gate(Semaphore);

impl Gate {
    fn release(&self, count: usize) {
        self.0.add_permits(count);
    }
}

/// The owner's topic with the observer and a third member admitted, the
/// outsider unknown.
struct World {
    store: Arc<MemoryCommitPort>,
    rec: Arc<Recording>,
    stub: Arc<StubConnectorFetch>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    /// The grant of `fake-docs`, whole origin.
    grant: Uuid,
    topic: Uuid,
    next_command: AtomicUsize,
    admission: ConnectorAdmission,
}

impl World {
    async fn new() -> Self {
        Self::limited(&wide()).await
    }

    async fn limited(limits: &ConnectorBudget) -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        store.set_handle(id(OWNER), "owner");
        store.set_handle(id(OBSERVER), "mina");
        store.set_handle(id(THIRD), "jun");
        let ids = FakeId::new(1_000_000, 1_000);
        let clock = Arc::new(FakeClock::new(NOW_MS));
        let opened = handle_open_topic(
            store.as_ref(),
            &ids,
            clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: id(0xC0DE_0000),
                title: "Failures".into(),
                purpose: "Explain every failure".into(),
            },
        )
        .await
        .expect("open topic");
        let world = Self {
            rec: Arc::new(Recording {
                store: store.clone(),
                calls: AtomicUsize::new(0),
                snapshots: AtomicUsize::new(0),
                batches: Mutex::new(Vec::new()),
                before_commit: Mutex::new(None),
                without_topic_guard: AtomicBool::new(false),
            }),
            stub: Arc::new(StubConnectorFetch::new(
                ConnectorsConfig::parse(CONFIG).expect("config"),
            )),
            // Both configured connections are granted whole: these tests are
            // not about scopes.
            grant: {
                seed_connector_scope(
                    store.as_ref(),
                    store.as_ref(),
                    opened.topic_id,
                    "fake-public",
                    "http://public-web.connector-fake.test:8090",
                    "/",
                )
                .await;
                seed_connector_scope(
                    store.as_ref(),
                    store.as_ref(),
                    opened.topic_id,
                    "fake-docs",
                    "http://connector-fake:8090",
                    "/",
                )
                .await
            },
            store,
            ids,
            clock,
            topic: opened.topic_id,
            next_command: AtomicUsize::new(1),
            admission: ConnectorAdmission::new(limits),
        };
        world.membership(OBSERVER, MembershipAction::Admit).await;
        world.membership(THIRD, MembershipAction::Admit).await;
        world
    }

    /// Every fetch waits at the returned gate.
    fn gated(&self) -> Arc<Gate> {
        let gate = Arc::new(Gate(Semaphore::new(0)));
        let hook = gate.clone();
        self.stub.on_fetch(Box::new(move || {
            let gate = hook.clone();
            Box::pin(async move {
                if let Ok(permit) = gate.0.acquire().await {
                    permit.forget();
                }
            }) as Pin<Box<dyn Future<Output = ()> + Send>>
        }));
        gate
    }

    fn command(&self) -> Uuid {
        id(0xC0DE_0000 + self.next_command.fetch_add(1, Ordering::SeqCst) as u128)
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

    fn ports_with<'a>(&'a self, fetch: &'a StubConnectorFetch) -> ConnectorPorts<'a> {
        ConnectorPorts {
            commit: self.rec.as_ref(),
            reads: self.rec.as_ref(),
            access: self.rec.as_ref(),
            fetch,
            ids: &self.ids,
            content: self.store.as_ref(),
            ledger: self.store.as_ref(),
            admission: &self.admission,
            clock: self.clock.as_ref(),
        }
    }

    fn ports(&self) -> ConnectorPorts<'_> {
        self.ports_with(self.stub.as_ref())
    }

    fn fetches(&self) -> usize {
        self.stub.calls().len()
    }

    fn batches(&self) -> Vec<CommitBatch> {
        self.rec.batches.lock().clone()
    }

    fn snapshots(&self) -> usize {
        self.rec.snapshots.load(Ordering::SeqCst)
    }

    async fn preview(
        &self,
        who: u128,
        connection: &str,
        address: &str,
    ) -> Result<OnlineMaterialPreviewWire, WorkbenchError> {
        preview_online_material(
            &self.ports(),
            &human(who),
            OnlineMaterialPreviewRequestWire {
                topic_id: self.topic,
                connection: connection.into(),
                address: address.into(),
            },
        )
        .await
    }

    fn request(
        &self,
        address: &str,
        expectation: OnlineExpectationWire,
    ) -> OnlineMaterialRegisterWire {
        OnlineMaterialRegisterWire {
            topic_id: self.topic,
            command_id: self.command(),
            connection: "fake-docs".into(),
            address: address.into(),
            title: "Online doc".into(),
            expectation,
        }
    }

    async fn register(
        &self,
        who: u128,
        request: OnlineMaterialRegisterWire,
    ) -> Result<OnlineMaterialReceiptWire, WorkbenchError> {
        register_online_material(&self.ports(), &human(who), request).await
    }

    /// Registers `address` as unconfirmed as `who`; the source must be failing.
    async fn unconfirmed(&self, who: u128, address: &str) -> Uuid {
        self.register(
            who,
            self.request(address, OnlineExpectationWire::Unconfirmed),
        )
        .await
        .expect("unconfirmed registration")
        .material_id
    }

    /// A fetched, confirmed registration of `address` as `who`.
    async fn confirmed(&self, who: u128, address: &str) -> Uuid {
        self.stub
            .script(address, fetched(address, RAW_BODY, Some(ETAG)));
        self.register(
            who,
            self.request(
                address,
                OnlineExpectationWire::Fetched {
                    sha256: sha256_hex(STORED_BODY),
                },
            ),
        )
        .await
        .expect("fetched registration")
        .material_id
    }

    fn import_request(
        &self,
        material: Uuid,
        expected_version: u64,
    ) -> ImportOnlineMaterialAgainRequestWire {
        ImportOnlineMaterialAgainRequestWire {
            topic_id: self.topic,
            command_id: self.command(),
            material_id: material,
            expected_version,
        }
    }

    async fn import(
        &self,
        who: u128,
        request: ImportOnlineMaterialAgainRequestWire,
    ) -> Result<ImportOnlineMaterialAgainWire, WorkbenchError> {
        import_online_material_again(&self.ports(), &human(who), request).await
    }

    fn workbench(&self) -> TopicWorkbenchService {
        TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    fn events(&self) -> usize {
        self.store.event_count()
    }

    fn material_events(&self) -> Vec<MaterialRegistered> {
        self.store
            .events()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::MaterialRegistered(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    fn revisions(&self) -> Vec<MaterialRevised> {
        self.store
            .events()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::MaterialRevised(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    /// Everything the ledger and the committed batches (content, receipts)
    /// hold, as text.
    fn stored_text(&self) -> String {
        format!("{:?}\n{:?}", self.store.events(), self.batches())
    }

    async fn cite(&self, who: u128, material: Uuid, version: u64) -> Result<(), WorkbenchError> {
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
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
                action: WorkbenchActionWire::RecordClaim {
                    body: "Claim".into(),
                    form: "Claim".into(),
                    state: "Verified fact".into(),
                    evidence: vec![MaterialCitationWire {
                        material_id: material,
                        version,
                    }],
                    condition: None,
                    review_result: Some("Checked".into()),
                    scope: None,
                    interprets: Vec::new(),
                },
            },
        )
        .await
        .map(|_| ())
    }
}

fn reference(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

async fn store_events(
    w: &World,
    material: Uuid,
    expected: u64,
    event: DomainEvent,
    texts: &[(&ContentRef, &str)],
) {
    w.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: material,
                version: expected,
            }],
            events: vec![RecordedDomainEvent {
                header: ideapot_kernel::hashchain::EventHeader {
                    schema_version: 1,
                    event_id: w.ids.next_event_id(),
                    causation_id: id(0xdead),
                    correlation_id: id(0xdead),
                    actor: human(OWNER).actor,
                    recorded_at: 1,
                    stream_id: material,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: texts
                .iter()
                .map(|(reference, body)| ContentWrite {
                    reference: (*reference).clone(),
                    body: (*body).into(),
                })
                .collect(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(OWNER),
                    command_type: "Fixture".into(),
                    scope_marker: material.to_string(),
                    key: w.ids.next_uuid(),
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .expect("fixture event");
}

/// A stored online registration owned by the owner (material `n`).
fn raw_online(w: &World, n: u128, issue: Option<ConnectorIssue>) -> MaterialRegistered {
    MaterialRegistered {
        schema_version: 1,
        material_id: id(n),
        topic_id: w.topic,
        title: reference(n * 10 + 1),
        body: reference(n * 10 + 2),
        original_location: Some(reference(n * 10 + 3)),
        source_revision: issue.is_none().then(|| reference(n * 10 + 4)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(OWNER),
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Web,
            connection: "fake-docs".into(),
            provider: reference(n * 10 + 5),
            boundary: SourceBoundary::ConnectionInternal,
            collected_at_micros: 1_700_000_000_000_000,
            version: issue.is_none().then_some(ConnectorVersion::ETag),
            format: issue.is_none().then_some(OnlineFormat::Markdown),
            body_sha256: issue
                .is_none()
                .then(|| ideapot_application::ContentDigest::of(b"text")),
            issue,
            revision: None,
            grant: Some(w.grant),
            git: None,
            conversation: None,
        }),
    }
}

async fn store_raw(w: &World, event: &MaterialRegistered, with_location: bool) {
    let base = event.material_id.as_u128() * 10;
    let title = reference(base + 1);
    let body = reference(base + 2);
    let location = reference(base + 3);
    let provider = reference(base + 5);
    let revision = reference(base + 4);
    let mut texts: Vec<(&ContentRef, &str)> = vec![(&title, "Stored title"), (&body, "text")];
    if with_location {
        texts.push((&location, DOC));
    }
    texts.push((&provider, "Fake team docs"));
    texts.push((&revision, ETAG));
    store_events(
        w,
        event.material_id,
        0,
        DomainEvent::MaterialRegistered(event.clone()),
        &texts,
    )
    .await;
}

fn revision_event(
    w: &World,
    material: u128,
    version: u64,
    connector: Option<ConnectorSource>,
) -> MaterialRevised {
    MaterialRevised {
        schema_version: 1,
        material_id: id(material),
        topic_id: w.topic,
        version,
        body: reference(material * 100 + 1),
        reason: reference(material * 100 + 2),
        revised_by: id(OWNER),
        attachment: None,
        connector,
    }
}

async fn store_revision(w: &World, event: MaterialRevised) {
    let material = event.material_id;
    let version = event.version - 1;
    let body = event.body.clone();
    let reason = event.reason.clone();
    let (provider, marker) = match &event.connector {
        Some(source) => (Some(source.provider.clone()), source.revision.clone()),
        None => (None, None),
    };
    let mut texts: Vec<(&ContentRef, &str)> = vec![(&body, "revised"), (&reason, "because")];
    if let Some(provider) = &provider {
        texts.push((provider, "Fake team docs"));
    }
    if let Some(marker) = &marker {
        texts.push((marker, ETAG));
    }
    store_events(
        w,
        material,
        version,
        DomainEvent::MaterialRevised(event),
        &texts,
    )
    .await;
}

fn fetched_source(w: &World, provider: u128, connection: &str) -> ConnectorSource {
    ConnectorSource {
        kind: ConnectorKind::Web,
        connection: connection.into(),
        provider: reference(provider),
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros: 1_700_000_000_000_000,
        version: Some(ConnectorVersion::ETag),
        format: Some(OnlineFormat::Markdown),
        body_sha256: Some(ideapot_application::ContentDigest::of(b"revised")),
        issue: None,
        revision: Some(reference(provider + 1)),
        git: None,
        grant: Some(w.grant),
        conversation: None,
    }
}

fn unconfirmed_reason(preview: &OnlineMaterialPreviewWire) -> &str {
    match preview {
        OnlineMaterialPreviewWire::Unconfirmed { reason, .. } => reason,
        other => panic!("expected an unconfirmed preview, got {other:?}"),
    }
}

// ── Failures are one fixed sentence ────────────────────────────────────────

#[tokio::test]
async fn every_issue_is_one_fixed_sentence_in_the_preview_and_the_registration() {
    let w = World::new().await;
    let issues = [
        ConnectorIssue::TimedOut,
        ConnectorIssue::TooLarge,
        ConnectorIssue::UnsupportedFormat,
        ConnectorIssue::AccessDenied,
        ConnectorIssue::NotFound,
        ConnectorIssue::ProviderError,
        ConnectorIssue::RateLimited,
        ConnectorIssue::InvalidResponse,
    ];
    let events = w.events();
    for (index, issue) in issues.into_iter().enumerate() {
        w.stub.script(DOC, failed(issue));
        let before = w.fetches();
        let preview = w.preview(OWNER, "fake-docs", DOC).await.unwrap();
        assert_eq!(unconfirmed_reason(&preview), sentence(issue), "{issue:?}");
        assert_eq!(w.fetches(), before + 1, "one fetch per preview: {issue:?}");
        // A registration that expected the document refuses with the fixed
        // sentence and writes nothing.
        let request = w.request(
            DOC,
            OnlineExpectationWire::Fetched {
                sha256: sha256_hex(STORED_BODY),
            },
        );
        assert_eq!(
            w.register(OWNER, request).await,
            Err(invalid(MessageCodeWire::OnlineRefetchFailed {
                issue: issue_wire(issue)
            })),
            "{issue:?}"
        );
        assert_eq!(w.fetches(), before + 2);
        assert_eq!(w.events(), events, "no event for {index}");
        assert!(w.batches().is_empty(), "no commit, content or receipt");
    }
}

#[tokio::test]
async fn bytes_that_cannot_be_normalized_are_the_same_closed_sentences() {
    let w = World::new().await;
    let too_long = "a".repeat(input_budget().web.max_chars as usize + 1);
    let cases: Vec<(&str, Vec<u8>, ConnectorIssue)> = vec![
        (
            "invalid utf-8",
            b"caf\xe9".to_vec(),
            ConnectorIssue::InvalidResponse,
        ),
        ("empty", Vec::new(), ConnectorIssue::InvalidResponse),
        ("blank", b" \n\t ".to_vec(), ConnectorIssue::InvalidResponse),
        (
            "control",
            b"a\x07b".to_vec(),
            ConnectorIssue::UnsupportedFormat,
        ),
        // The format-character decision: bidirectional and zero-width
        // characters hide or reorder text, so the document is not plain text.
        (
            "zero width space",
            "a\u{200b}b".as_bytes().to_vec(),
            ConnectorIssue::UnsupportedFormat,
        ),
        (
            "bidi override",
            "a\u{202e}b".as_bytes().to_vec(),
            ConnectorIssue::UnsupportedFormat,
        ),
        (
            "tag character",
            "a\u{e0041}b".as_bytes().to_vec(),
            ConnectorIssue::UnsupportedFormat,
        ),
        (
            "too many characters",
            too_long.into_bytes(),
            ConnectorIssue::TooLarge,
        ),
    ];
    let events_before = w.events();
    for (name, bytes, issue) in cases {
        w.stub.script(DOC, fetched(DOC, &bytes, None));
        let preview = w.preview(OWNER, "fake-docs", DOC).await.unwrap();
        assert_eq!(unconfirmed_reason(&preview), sentence(issue), "{name}");
    }
    assert_eq!(w.events(), events_before);
    // A registration whose re-fetch hits the same normalization failure is
    // refused with the fixed sentence and writes nothing.
    w.stub
        .script(DOC, fetched(DOC, "a\u{202e}b".as_bytes(), None));
    assert_eq!(
        w.register(
            OWNER,
            w.request(
                DOC,
                OnlineExpectationWire::Fetched {
                    sha256: sha256_hex(STORED_BODY),
                },
            ),
        )
        .await,
        Err(invalid(MessageCodeWire::OnlineRefetchFailed {
            issue: ConnectorIssueWire::UnsupportedFormat
        }))
    );
    assert_eq!(w.events(), events_before);
    assert!(w.batches().is_empty());
    // Joiners and a leading byte order mark remain plain text.
    for text in ["\u{feff}ok", "👨\u{200d}👩 team", "می\u{200c}خواهم"] {
        w.stub.script(DOC, fetched(DOC, text.as_bytes(), None));
        assert!(matches!(
            w.preview(OWNER, "fake-docs", DOC).await.unwrap(),
            OnlineMaterialPreviewWire::Fetched { .. }
        ));
    }
}

#[tokio::test]
async fn policy_and_input_refusals_are_never_issues_and_never_recorded() {
    let w = World::new().await;
    let events = w.events();
    // Input and policy refusals: no port call at all.
    assert_eq!(
        w.preview(OWNER, "", DOC).await,
        Err(invalid(MessageCodeWire::Choose {
            field: RefusalFieldWire::OnlineSource
        }))
    );
    for (connection, address) in [
        ("nope", DOC),
        ("fake-docs", "http://elsewhere.example:8090/docs/tracer.md"),
        ("fake-docs", "http://connector-fake:9999/docs/tracer.md"),
        ("fake-public", DOC),
    ] {
        assert_eq!(
            w.preview(OWNER, connection, address).await,
            Err(invalid(MessageCodeWire::OnlineAddressNotAllowed)),
            "{connection} {address}"
        );
    }
    assert_eq!(w.fetches(), 0);
    // The port's own refusal (a private redirect target) is the same
    // sentence, and registering as unconfirmed does not record it.
    w.stub.script(DOC, WebFetchOutcome::Refused);
    assert_eq!(
        w.preview(OWNER, "fake-docs", DOC).await,
        Err(invalid(MessageCodeWire::OnlineAddressNotAllowed))
    );
    assert_eq!(
        w.register(OWNER, w.request(DOC, OnlineExpectationWire::Unconfirmed))
            .await,
        Err(invalid(MessageCodeWire::OnlineAddressNotAllowed))
    );
    assert_eq!(w.events(), events);
    assert!(w.batches().is_empty());
}

// ── The explicit unconfirmed registration ──────────────────────────────────

#[tokio::test]
async fn an_unconfirmed_registration_records_only_the_observed_reason_and_replays_without_fetching()
{
    let w = World::new().await;
    w.stub.script(DOC, failed(ConnectorIssue::ProviderError));
    let request = w.request(DOC, OnlineExpectationWire::Unconfirmed);
    let receipt = w.register(OWNER, request.clone()).await.unwrap();
    assert_eq!(w.fetches(), 1, "the server fetched once");
    let events = w.material_events();
    assert_eq!(events.len(), 1);
    let connector = events[0].connector.as_ref().unwrap();
    assert_eq!(connector.issue, Some(ConnectorIssue::ProviderError));
    assert_eq!(w.store.content(&events[0].body).as_deref(), Some(""));
    assert_eq!(events[0].audience, MaterialAudience::Registrant);
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    let material = &view.materials[0];
    assert!(material.unconfirmed && material.excluded);
    let online = material.online.as_ref().unwrap();
    assert_eq!(
        online.issue.as_deref(),
        Some(sentence(ConnectorIssue::ProviderError))
    );
    assert!(online.can_import_again);
    assert_eq!(
        material.versions[0].online_issue.as_deref(),
        Some(sentence(ConnectorIssue::ProviderError))
    );
    // Only its registrant sees it.
    let other = w.workbench().read(id(OBSERVER), w.topic).await.unwrap();
    assert!(other.materials.is_empty());
    // Replay: the same receipt, no new fetch, no new event.
    assert_eq!(w.register(OWNER, request).await.unwrap(), receipt);
    assert_eq!(w.fetches(), 1);
    assert_eq!(w.material_events().len(), 1);
    // The source recovered: the registration is refused with the 11.1
    // sentence and nothing is written.
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    assert_eq!(
        w.register(OWNER, w.request(DOC, OnlineExpectationWire::Unconfirmed))
            .await,
        Err(invalid(MessageCodeWire::OnlineNowFetchable))
    );
    assert_eq!(w.material_events().len(), 1);
    assert_eq!(w.batches().len(), 1);
}

// ── Import again ───────────────────────────────────────────────────────────

#[tokio::test]
async fn a_failed_import_again_changes_nothing_and_is_a_new_attempt_each_time() {
    let w = World::new().await;
    w.stub.script(DOC, failed(ConnectorIssue::ProviderError));
    let material = w.unconfirmed(OWNER, DOC).await;
    let events = w.events();
    let batches = w.batches().len();
    let command = w.import_request(material, 1);
    let first_fetches = w.fetches();
    // The latest failure is shown to the requester only; the stored reason is
    // the registration's.
    w.stub.script(DOC, failed(ConnectorIssue::NotFound));
    let answer = w.import(OWNER, command.clone()).await.unwrap();
    assert_eq!(
        answer,
        ImportOnlineMaterialAgainWire {
            outcome: ImportOnlineOutcomeWire::Unconfirmed,
            version: None,
            reason: Some(sentence(ConnectorIssue::NotFound).into()),
            cursor: None,
        }
    );
    assert_eq!(w.fetches(), first_fetches + 1);
    assert_eq!(w.events(), events);
    assert_eq!(w.batches().len(), batches, "no content, event or receipt");
    assert_eq!(
        w.material_events()[0].connector.as_ref().unwrap().issue,
        Some(ConnectorIssue::ProviderError)
    );
    // The same command id again has no receipt to replay: a new attempt.
    let again = w.import(OWNER, command).await.unwrap();
    assert_eq!(again.outcome, ImportOnlineOutcomeWire::Unconfirmed);
    assert_eq!(w.fetches(), first_fetches + 2);
    // Normalization failures are failures too, with the same shape.
    w.stub.script(DOC, fetched(DOC, b"a\x07", None));
    let answer = w
        .import(OWNER, w.import_request(material, 1))
        .await
        .unwrap();
    assert_eq!(
        answer.reason.as_deref(),
        Some(sentence(ConnectorIssue::UnsupportedFormat))
    );
    assert_eq!(w.events(), events);
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    assert_eq!(view.materials[0].version, 1);
    assert!(view.materials[0].online.as_ref().unwrap().can_import_again);
}

/// The request to delete `material` as a batch the store commits directly, on
/// the material's own stream at its current version.
async fn deletion_request(w: &World, material: Uuid, version: u64) -> CommitBatch {
    let stream_version = w.store.load_events(material).await.unwrap().len() as u64;
    let event =
        DomainEvent::MaterialDeletionRequested(ideapot_application::MaterialDeletionRequested {
            schema_version: 1,
            topic_id: w.topic,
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
            header: ideapot_application::EventHeader {
                schema_version: 1,
                event_id: id(0xDE1E_0001),
                causation_id: material,
                correlation_id: material,
                actor: human(OWNER).actor,
                recorded_at: 1,
                stream_id: material,
                payload: canonicalize(&event),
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
                scope_marker: w.topic.to_string(),
                key: id(0xDE1E_1000),
            },
            request_digest: [0; 32],
            result_bytes: Vec::new(),
        },
    }
}

#[tokio::test]
async fn a_request_that_commits_after_import_again_fetched_is_a_conflict_and_stores_no_body() {
    let w = World::new().await;
    w.stub.script(DOC, failed(ConnectorIssue::ProviderError));
    let material = w.unconfirmed(OWNER, DOC).await;
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let batches = w.batches().len();
    // The request commits after the import read the material and fetched the
    // text, and before the import commits; only the material stream's version
    // fence can refuse the import.
    w.rec.without_topic_guard.store(true, Ordering::SeqCst);
    *w.rec.before_commit.lock() = Some(deletion_request(&w, material, 1).await);

    assert_eq!(
        w.import(OWNER, w.import_request(material, 1)).await,
        Err(WorkbenchError::Conflict)
    );

    let judged: Vec<CommitBatch> = w.batches()[batches..].to_vec();
    assert_eq!(judged.len(), 1, "one import commit was judged");
    assert!(
        !judged[0].content_writes.is_empty(),
        "the import carried the fetched text"
    );
    for write in &judged[0].content_writes {
        assert_eq!(
            w.store.content(&write.reference),
            None,
            "no body of the refused import is readable"
        );
    }
    assert!(w.revisions().is_empty(), "the import recorded no revision");
    assert!(w
        .store
        .events()
        .iter()
        .any(|recorded| matches!(recorded.event, DomainEvent::MaterialDeletionRequested(_))));
}

#[tokio::test]
async fn a_successful_import_again_is_a_new_version_the_registrant_can_cite() {
    let w = World::new().await;
    w.stub.script(DOC, failed(ConnectorIssue::ProviderError));
    let material = w.unconfirmed(OWNER, DOC).await;
    // The unconfirmed version cannot be cited.
    assert_eq!(
        w.cite(OWNER, material, 1).await,
        Err(invalid(MessageCodeWire::EvidenceNotFetched))
    );
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let request = w.import_request(material, 1);
    let snapshots = w.snapshots();
    let fetches = w.fetches();
    let answer = w.import(OWNER, request.clone()).await.unwrap();
    assert_eq!(answer.outcome, ImportOnlineOutcomeWire::Imported);
    assert_eq!(answer.version, Some(2));
    assert!(answer.cursor.is_some() && answer.reason.is_none());
    assert_eq!(w.snapshots(), snapshots + 1, "one snapshot per import");
    assert_eq!(w.fetches(), fetches + 1);
    // One MaterialRevised with a fetched, issue-free source of the same
    // connection and the fixed reason.
    let revisions = w.revisions();
    assert_eq!(revisions.len(), 1);
    let revision = &revisions[0];
    assert_eq!(revision.version, 2);
    let source = revision.connector.as_ref().unwrap();
    assert!(source.issue.is_none());
    assert_eq!(source.connection, "fake-docs");
    assert_eq!(
        source.body_sha256,
        Some(ideapot_application::ContentDigest::of(
            STORED_BODY.as_bytes()
        ))
    );
    assert_eq!(
        w.store.content(&revision.body).as_deref(),
        Some(STORED_BODY)
    );
    assert_eq!(
        w.store.content(&revision.reason).as_deref(),
        Some("Imported again after an unconfirmed import.")
    );
    assert_eq!(
        w.store
            .content(source.revision.as_ref().unwrap())
            .as_deref(),
        Some(ETAG)
    );
    assert_eq!(
        w.store.content(&source.provider).as_deref(),
        Some("Fake team docs")
    );
    // A private revision joins the one reaction path: one event, the topic
    // snapshot guard, the topic and material streams declared at their
    // versions.
    let batch = w.batches().last().cloned().unwrap();
    assert_eq!(batch.events.len(), 1);
    assert!(batch.topic_guard.is_some());
    assert!(batch
        .expected_versions
        .iter()
        .any(|expected| expected.stream_id == material && expected.version == 1));
    assert!(batch
        .expected_versions
        .iter()
        .any(|expected| expected.stream_id == w.topic));
    // The independent oracle of the request digest: hand-written bytes.
    let mut bytes = b"online-import-again-v1".to_vec();
    bytes.extend_from_slice(&w.topic.as_u128().to_be_bytes());
    bytes.extend_from_slice(&material.as_u128().to_be_bytes());
    bytes.extend_from_slice(&1u64.to_be_bytes());
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    assert_eq!(batch.idempotency.request_digest, digest);
    assert_eq!(
        batch.idempotency.key.command_type,
        "ImportOnlineMaterialAgain"
    );
    // S-05: version 2 is confirmed, citable and shows its own marker.
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    let wire = &view.materials[0];
    assert_eq!(wire.version, 2);
    assert!(!wire.unconfirmed && !wire.excluded);
    assert_eq!(wire.source_revision, ETAG);
    let online = wire.online.as_ref().unwrap();
    assert!(online.issue.is_none() && !online.can_import_again);
    assert_eq!(online.version_kind.as_deref(), Some("ETag"));
    assert_eq!(
        online.sha256.as_deref(),
        Some(sha256_hex(STORED_BODY).as_str())
    );
    assert_eq!(
        wire.versions[0].online_issue.as_deref(),
        Some(sentence(ConnectorIssue::ProviderError))
    );
    assert!(wire.versions[1].online_issue.is_none());
    let old = w
        .workbench()
        .material(id(OWNER), w.topic, material, Some(1))
        .await
        .unwrap();
    assert_eq!(old.body, "");
    let new = w
        .workbench()
        .material(id(OWNER), w.topic, material, Some(2))
        .await
        .unwrap();
    assert_eq!(new.body, STORED_BODY);
    // Version 1 stays unciteable (stale); version 2 can be cited.
    assert_eq!(
        w.cite(OWNER, material, 1).await,
        Err(WorkbenchError::Conflict)
    );
    w.cite(OWNER, material, 2).await.unwrap();
    // Replay: the same answer, no fetch, no new event.
    let events = w.events();
    let fetches = w.fetches();
    let replay = w.import(OWNER, request).await.unwrap();
    assert_eq!(replay, answer);
    assert_eq!(w.fetches(), fetches);
    assert_eq!(w.events(), events);
    assert_eq!(w.revisions().len(), 1);
}

#[tokio::test]
async fn import_again_is_authorized_before_replay_and_for_the_registrant_only() {
    let w = World::new().await;
    // The observer registers their own online material.
    w.stub.script(DOC, failed(ConnectorIssue::NotFound));
    let theirs = w.unconfirmed(OBSERVER, DOC).await;
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let request = w.import_request(theirs, 1);
    let answer = w.import(OBSERVER, request.clone()).await.unwrap();
    assert_eq!(answer.version, Some(2));
    let fetches = w.fetches();
    // Another member cannot see it, and says nothing of it.
    assert_eq!(
        w.import(OWNER, w.import_request(theirs, 2)).await,
        Err(invalid(MessageCodeWire::OnlineMaterialUnavailable))
    );
    assert_eq!(
        w.import(OWNER, w.import_request(id(424242), 1)).await,
        Err(invalid(MessageCodeWire::OnlineMaterialUnavailable))
    );
    assert_eq!(
        w.import(OWNER, w.import_request(theirs, 0)).await,
        Err(invalid(MessageCodeWire::OnlineMaterialUnavailable))
    );
    // A non-member and a missing topic are `not found`.
    assert_eq!(
        w.import(OUTSIDER, w.import_request(theirs, 2)).await,
        Err(WorkbenchError::NotFound)
    );
    let mut elsewhere = w.import_request(theirs, 2);
    elsewhere.topic_id = id(7777);
    assert_eq!(
        w.import(OWNER, elsewhere).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.fetches(), fetches);
    // A removed member's replay is `not found`, never the stored answer.
    w.membership(OBSERVER, MembershipAction::Remove).await;
    assert_eq!(
        w.import(OBSERVER, request).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.fetches(), fetches);
}

#[tokio::test]
async fn only_an_unconfirmed_current_version_can_be_imported_again() {
    let w = World::new().await;
    // A material somebody else registered and the viewer can see: a shared
    // Markdown material, not an online one.
    let mut shared = raw_online(&w, 31, None);
    shared.connector = None;
    shared.source_revision = None;
    shared.original_location = None;
    shared.audience = MaterialAudience::TopicMembers;
    store_raw(&w, &shared, false).await;
    assert_eq!(
        w.import(OBSERVER, w.import_request(id(31), 1)).await,
        Err(invalid(MessageCodeWire::OnlineNotRegistrant))
    );
    // The registrant of a plain material and of a confirmed online material.
    assert_eq!(
        w.import(OWNER, w.import_request(id(31), 1)).await,
        Err(invalid(MessageCodeWire::OnlineNotUnconfirmed))
    );
    let confirmed = w.confirmed(OWNER, OTHER).await;
    let fetches = w.fetches();
    assert_eq!(
        w.import(OWNER, w.import_request(confirmed, 1)).await,
        Err(invalid(MessageCodeWire::OnlineNotUnconfirmed))
    );
    // A stale version is a conflict.
    w.stub.script(DOC, failed(ConnectorIssue::TimedOut));
    let unconfirmed = w.unconfirmed(OWNER, DOC).await;
    let fetches_before_conflict = w.fetches();
    assert_eq!(
        w.import(OWNER, w.import_request(unconfirmed, 2)).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(w.fetches(), fetches_before_conflict);
    assert_eq!(fetches + 1, fetches_before_conflict);
    // After a success the current version is confirmed: a second import with
    // the old version says so.
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    w.import(OWNER, w.import_request(unconfirmed, 1))
        .await
        .unwrap();
    assert_eq!(
        w.import(OWNER, w.import_request(unconfirmed, 1)).await,
        Err(invalid(MessageCodeWire::OnlineNotUnconfirmed))
    );
    // A withdrawn material cannot be imported again.
    w.stub.script(OTHER, failed(ConnectorIssue::NotFound));
    w.stub.script(DOC, failed(ConnectorIssue::NotFound));
    let second = w.unconfirmed(OWNER, DOC).await;
    handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: w.store.as_ref(),
            reads: w.store.clone(),
            access: w.store.clone(),
            blobs: &MemoryBlobStore::new(),
            content_store: w.store.as_ref(),
            extraction: &StubExtractionPort::new(),
            ids: &w.ids,
            clock: w.clock.as_ref(),
        },
        &human(OWNER),
        WorkbenchCommandWire {
            command_id: w.command(),
            topic_id: w.topic,
            action: WorkbenchActionWire::WithdrawMaterial {
                material_id: second,
                reason: "Retired".into(),
            },
        },
    )
    .await
    .unwrap();
    let fetches = w.fetches();
    assert_eq!(
        w.import(OWNER, w.import_request(second, 1)).await,
        Err(invalid(MessageCodeWire::MaterialWithdrawn))
    );
    assert_eq!(w.fetches(), fetches);
}

#[tokio::test]
async fn a_connection_that_left_the_configuration_is_a_failure_without_a_fetch() {
    let w = World::new().await;
    w.stub.script(DOC, failed(ConnectorIssue::ProviderError));
    let material = w.unconfirmed(OWNER, DOC).await;
    let events = w.events();
    let batches = w.batches().len();
    // The deployment no longer has `fake-docs`.
    let gone = StubConnectorFetch::new(ConnectorsConfig::parse(CONFIG_WITHOUT_DOCS).unwrap());
    gone.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let answer = import_online_material_again(
        &w.ports_with(&gone),
        &human(OWNER),
        w.import_request(material, 1),
    )
    .await
    .unwrap();
    assert_eq!(
        answer.reason.as_deref(),
        Some("The connection is not configured")
    );
    assert_eq!(answer.outcome, ImportOnlineOutcomeWire::Unconfirmed);
    assert!(gone.calls().is_empty(), "no fetch");
    assert_eq!(w.events(), events);
    assert_eq!(w.batches().len(), batches);
    // Nothing stored carries that issue: it is a response sentence only.
    assert!(!w.stored_text().contains("ConnectionNotConfigured"));
    // A connection whose origin moved is the policy refusal, not a failure.
    let moved = StubConnectorFetch::new(ConnectorsConfig::parse(CONFIG_MOVED).unwrap());
    assert_eq!(
        import_online_material_again(
            &w.ports_with(&moved),
            &human(OWNER),
            w.import_request(material, 1),
        )
        .await,
        Err(invalid(MessageCodeWire::OnlineAddressNotAllowed))
    );
    assert!(moved.calls().is_empty());
    // The port's refusal at fetch time is the same sentence and writes nothing.
    w.stub.script(DOC, WebFetchOutcome::Refused);
    assert_eq!(
        w.import(OWNER, w.import_request(material, 1)).await,
        Err(invalid(MessageCodeWire::OnlineAddressNotAllowed))
    );
    assert_eq!(w.events(), events);
}

#[tokio::test]
async fn a_lost_original_location_or_contradicting_revisions_make_import_again_unavailable() {
    let w = World::new().await;
    // The stored address cannot be read.
    let no_text = raw_online(&w, 41, Some(ConnectorIssue::NotFound));
    store_raw(&w, &no_text, false).await;
    assert_eq!(
        w.import(OWNER, w.import_request(id(41), 1)).await,
        Err(WorkbenchError::Unavailable)
    );
    assert_eq!(w.fetches(), 0);

    // Between-event contradictions: each fails closed for every read.
    let cases: Vec<(&str, u128, Option<ConnectorSource>)> = vec![
        ("online material revised without its source", 51, None),
        (
            "online material revised with another connection",
            52,
            Some(fetched_source(&w, 5290, "fake-public")),
        ),
    ];
    for (name, material, connector) in cases {
        let w = World::new().await;
        let registered = raw_online(&w, material, Some(ConnectorIssue::NotFound));
        store_raw(&w, &registered, true).await;
        store_revision(&w, revision_event(&w, material, 2, connector)).await;
        assert_eq!(
            w.workbench().read(id(OWNER), w.topic).await.map(|_| ()),
            Err(WorkbenchError::Unavailable),
            "{name}: S-05 read"
        );
        assert_eq!(
            w.import(OWNER, w.import_request(id(material), 2)).await,
            Err(WorkbenchError::Unavailable),
            "{name}: import"
        );
        assert_eq!(
            w.cite(OWNER, id(material), 2).await,
            Err(WorkbenchError::Unavailable),
            "{name}: citation"
        );
        assert_eq!(w.fetches(), 0);
    }
    // A plain material revised with an online source.
    let w = World::new().await;
    let mut plain = raw_online(&w, 53, None);
    plain.connector = None;
    plain.source_revision = None;
    plain.original_location = None;
    store_raw(&w, &plain, false).await;
    store_revision(
        &w,
        revision_event(&w, 53, 2, Some(fetched_source(&w, 5390, "fake-docs"))),
    )
    .await;
    assert_eq!(
        w.workbench().read(id(OWNER), w.topic).await.map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
    // The well-formed twin reads fine.
    let w = World::new().await;
    let registered = raw_online(&w, 54, Some(ConnectorIssue::NotFound));
    store_raw(&w, &registered, true).await;
    store_revision(
        &w,
        revision_event(&w, 54, 2, Some(fetched_source(&w, 5490, "fake-docs"))),
    )
    .await;
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    assert_eq!(view.materials[0].version, 2);
    assert!(!view.materials[0].excluded);
}

#[tokio::test]
async fn a_rolled_back_import_again_leaves_no_event_content_or_receipt() {
    use ideapot_application::testkit::conformance::persistence::CommitStage;
    let w = World::new().await;
    w.stub.script(DOC, failed(ConnectorIssue::ProviderError));
    let material = w.unconfirmed(OWNER, DOC).await;
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let request = w.import_request(material, 1);
    let events = w.events();
    w.store.fail_next_commit_at(CommitStage::TransactionCommit);
    assert!(w.import(OWNER, request.clone()).await.is_err());
    assert_eq!(w.events(), events);
    // The retry is a first execution and records exactly one revision.
    let answer = w.import(OWNER, request).await.unwrap();
    assert_eq!(answer.version, Some(2));
    assert_eq!(w.revisions().len(), 1);
}

// ── Admission ──────────────────────────────────────────────────────────────

const MEMBER_BUSY: MessageCodeWire = MessageCodeWire::ImportInProgress;
const MEMBER_RATE: MessageCodeWire = MessageCodeWire::ImportRateLimited;
const BUSY: MessageCodeWire = MessageCodeWire::ImportsBusy;

/// Runs `first` (which waits at the gate) beside `second`, started once the
/// first has reached the port; the gate then opens for `first`.
async fn beside<A, B>(
    w: &World,
    gate: &Gate,
    started: usize,
    first: impl Future<Output = A>,
    second: impl Future<Output = B>,
    release: usize,
) -> (A, B) {
    let watcher = async {
        while w.fetches() < started {
            tokio::task::yield_now().await;
        }
        let result = second.await;
        gate.release(release);
        result
    };
    tokio::join!(first, watcher)
}

#[tokio::test]
async fn a_second_fetch_of_the_same_member_is_refused_at_once_by_every_fetching_command() {
    let limits = ConnectorBudget {
        max_concurrent_per_member: 1,
        ..wide()
    };
    let w = World::limited(&limits).await;
    // An unconfirmed material to import again, set up before any gate.
    w.stub.script(DOC, failed(ConnectorIssue::NotFound));
    let material = w.unconfirmed(OWNER, DOC).await;
    let events = w.events();
    let gate = w.gated();
    w.stub.script(OTHER, fetched(OTHER, RAW_BODY, Some(ETAG)));
    let batches = w.batches().len();
    let before = w.fetches();
    // The first preview waits inside its fetch; each other command of the
    // same member is refused before any fetch.
    let (first, second) = beside(
        &w,
        &gate,
        before + 1,
        w.preview(OWNER, "fake-docs", OTHER),
        w.preview(OWNER, "fake-docs", DOC),
        1,
    )
    .await;
    assert!(matches!(
        first,
        Ok(OnlineMaterialPreviewWire::Fetched { .. })
    ));
    assert_eq!(second, Err(invalid(MEMBER_BUSY)));
    assert_eq!(w.fetches(), before + 1, "the second target was never hit");
    let register = w.request(DOC, OnlineExpectationWire::Unconfirmed);
    let (_, second) = beside(
        &w,
        &gate,
        before + 2,
        w.preview(OWNER, "fake-docs", OTHER),
        w.register(OWNER, register),
        1,
    )
    .await;
    assert_eq!(second, Err(invalid(MEMBER_BUSY)));
    let import = w.import_request(material, 1);
    let (_, second) = beside(
        &w,
        &gate,
        before + 3,
        w.preview(OWNER, "fake-docs", OTHER),
        w.import(OWNER, import),
        1,
    )
    .await;
    assert_eq!(second, Err(invalid(MEMBER_BUSY)));
    assert_eq!(w.fetches(), before + 3, "only the three first fetches ran");
    assert_eq!(w.events(), events, "a refusal writes nothing");
    assert_eq!(w.batches().len(), batches);
    // Another member is not held by it, and the first member is free again.
    gate.release(2);
    assert!(w.preview(OBSERVER, "fake-docs", OTHER).await.is_ok());
    assert!(w.preview(OWNER, "fake-docs", OTHER).await.is_ok());
}

#[tokio::test]
async fn the_window_counts_granted_starts_whatever_their_result_and_expires_on_the_clock() {
    let limits = ConnectorBudget {
        member_fetches_per_window: 3,
        member_window_ms: 60_000,
        ..wide()
    };
    let w = World::limited(&limits).await;
    w.stub.script(DOC, failed(ConnectorIssue::TimedOut));
    w.stub.script(OTHER, fetched(OTHER, RAW_BODY, Some(ETAG)));
    // A failing, a succeeding and a failing start.
    w.preview(OWNER, "fake-docs", DOC).await.unwrap();
    w.preview(OWNER, "fake-docs", OTHER).await.unwrap();
    w.preview(OWNER, "fake-docs", DOC).await.unwrap();
    let fetches = w.fetches();
    for _ in 0..3 {
        assert_eq!(
            w.preview(OWNER, "fake-docs", OTHER).await,
            Err(invalid(MEMBER_RATE))
        );
    }
    assert_eq!(w.fetches(), fetches, "the refused starts hit nothing");
    // Another member has their own window.
    assert!(w.preview(OBSERVER, "fake-docs", OTHER).await.is_ok());
    // Just before the window ends it still refuses; at its end the three
    // starts have expired and exactly three more are allowed (refusals did
    // not count).
    w.clock.set_time(NOW_MS + 59_999);
    assert_eq!(
        w.preview(OWNER, "fake-docs", OTHER).await,
        Err(invalid(MEMBER_RATE))
    );
    w.clock.set_time(NOW_MS + 60_000);
    for _ in 0..3 {
        assert!(w.preview(OWNER, "fake-docs", OTHER).await.is_ok());
    }
    assert_eq!(
        w.preview(OWNER, "fake-docs", OTHER).await,
        Err(invalid(MEMBER_RATE))
    );
}

#[tokio::test]
async fn the_connection_and_process_limits_refuse_with_the_busy_sentence() {
    let limits = ConnectorBudget {
        max_concurrent: 2,
        max_concurrent_per_connection: 1,
        max_concurrent_per_member: 1,
        ..wide()
    };
    let w = World::limited(&limits).await;
    let gate = w.gated();
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    w.stub
        .script(PUBLIC_DOC, fetched(PUBLIC_DOC, RAW_BODY, Some(ETAG)));
    // Member 1 holds `fake-docs`; member 2 on the same connection is refused;
    // member 2 on `fake-public` runs; a third member is then refused by the
    // process limit on any connection.
    let first = w.preview(OWNER, "fake-docs", DOC);
    let rest = async {
        while w.fetches() < 1 {
            tokio::task::yield_now().await;
        }
        let same_connection = w.preview(OBSERVER, "fake-docs", DOC).await;
        assert_eq!(same_connection, Err(invalid(BUSY)));
        assert_eq!(w.fetches(), 1, "the connection limit hit nothing");
        let other = w.preview(OBSERVER, "fake-public", PUBLIC_DOC);
        let third = async {
            while w.fetches() < 2 {
                tokio::task::yield_now().await;
            }
            let refused = w.preview(THIRD, "fake-docs", DOC).await;
            assert_eq!(refused, Err(invalid(BUSY)));
            let refused = w.preview(THIRD, "fake-public", PUBLIC_DOC).await;
            assert_eq!(refused, Err(invalid(BUSY)));
            assert_eq!(w.fetches(), 2, "the process limit hit nothing");
            gate.release(2);
        };
        let (other, ()) = tokio::join!(other, third);
        other
    };
    let (first, other) = tokio::join!(first, rest);
    assert!(first.is_ok() && other.is_ok());
    // Everything is released.
    gate.release(1);
    assert!(w.preview(THIRD, "fake-docs", DOC).await.is_ok());
}

#[tokio::test]
async fn admission_comes_after_authorization_replay_input_and_policy() {
    let limits = ConnectorBudget {
        member_fetches_per_window: 1,
        ..wide()
    };
    let w = World::limited(&limits).await;
    w.stub.script(DOC, failed(ConnectorIssue::NotFound));
    // Refusals before the fetch do not burn the window.
    assert_eq!(
        w.preview(OUTSIDER, "fake-docs", DOC).await,
        Err(WorkbenchError::NotFound)
    );
    for _ in 0..3 {
        assert_eq!(
            w.preview(OWNER, "fake-docs", "http://elsewhere.example/x.md")
                .await,
            Err(invalid(MessageCodeWire::OnlineAddressNotAllowed))
        );
        assert_eq!(
            w.preview(OWNER, "", DOC).await,
            Err(invalid(MessageCodeWire::Choose {
                field: RefusalFieldWire::OnlineSource
            }))
        );
    }
    assert_eq!(w.fetches(), 0);
    // The one start of the window registers the unconfirmed material.
    let request = w.request(DOC, OnlineExpectationWire::Unconfirmed);
    let receipt = w.register(OWNER, request.clone()).await.unwrap();
    // A new command is refused by the window; the replay of the first is
    // served without admission.
    assert_eq!(
        w.register(OWNER, w.request(DOC, OnlineExpectationWire::Unconfirmed))
            .await,
        Err(invalid(MEMBER_RATE))
    );
    assert_eq!(w.register(OWNER, request).await.unwrap(), receipt);
    assert_eq!(w.fetches(), 1);
    assert_eq!(w.material_events().len(), 1);
}

#[tokio::test]
async fn every_way_a_fetch_can_end_releases_its_permit() {
    let limits = ConnectorBudget {
        max_concurrent: 1,
        max_concurrent_per_connection: 1,
        max_concurrent_per_member: 1,
        ..wide()
    };
    let w = World::limited(&limits).await;
    let outcomes = [
        fetched(DOC, RAW_BODY, Some(ETAG)),
        failed(ConnectorIssue::TimedOut),
        WebFetchOutcome::Refused,
        fetched(DOC, b"a\x07", None),
        failed(ConnectorIssue::RateLimited),
    ];
    for outcome in outcomes {
        w.stub.script(DOC, outcome);
        let _ = w.preview(OWNER, "fake-docs", DOC).await;
    }
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    assert!(w.preview(OWNER, "fake-docs", DOC).await.is_ok());
    assert_eq!(w.fetches(), 6);
}

// ── Provider text reaches nothing ──────────────────────────────────────────

#[tokio::test]
async fn provider_text_in_a_failed_document_reaches_no_record_response_log_or_span() {
    let capture = LogCapture::start();
    let w = World::new().await;
    // A document that fails normalization is not stored; its text is the
    // provider's alone.
    let hostile = format!("{MARKER}\u{7} {MARKER}");
    w.stub
        .script(DOC, fetched(DOC, hostile.as_bytes(), Some(MARKER)));
    let preview = w.preview(OWNER, "fake-docs", DOC).await.unwrap();
    let preview_text = format!("{preview:?}");
    let receipt = w
        .register(OWNER, w.request(DOC, OnlineExpectationWire::Unconfirmed))
        .await
        .unwrap();
    let material = receipt.material_id;
    let answer = w
        .import(OWNER, w.import_request(material, 1))
        .await
        .unwrap();
    let answer_text = format!("{answer:?}");
    let refusal = w
        .register(
            OWNER,
            w.request(
                DOC,
                OnlineExpectationWire::Fetched {
                    sha256: sha256_hex(STORED_BODY),
                },
            ),
        )
        .await
        .unwrap_err();
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    let detail = w
        .workbench()
        .material(id(OWNER), w.topic, material, None)
        .await
        .unwrap();
    for (place, text) in [
        ("preview", preview_text),
        ("import answer", answer_text),
        ("refusal", format!("{refusal:?}")),
        ("ledger and batches", w.stored_text()),
        ("topic read", serde_json::to_string(&view).unwrap()),
        ("material read", serde_json::to_string(&detail).unwrap()),
        ("log and span", capture.text()),
    ] {
        assert!(!text.contains(MARKER), "{place}: {text}");
    }
    // The commands did log their closed labels, so the capture is live.
    let text = capture.text();
    assert!(text.contains("ImportOnlineMaterialAgain"), "{text}");
    assert!(text.contains("RegisterOnlineMaterial"), "{text}");
}
