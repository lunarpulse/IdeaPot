// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Connection credentials (epic 11 entry 3) against the in-memory ledger and
//! the stub fetch port, whose scripted secret files and provider
//! authentication are the oracle: the secret is read once per fetch and only
//! after authorization, replay, the policy check and admission; a missing or
//! unusable file is `CredentialsMissing` with no request; a provider denial
//! re-reads the file and retries once, only with a changed value and time
//! left; a response that echoes the secret is invalid; and the secret (in
//! plain, base64, hex and percent form) reaches no event, content, receipt,
//! response, error, log or span.

use ideapot_wire::ConnectorIssueWire;
use ideapot_wire::MessageCodeWire;
use std::future::Future;
use std::pin::Pin;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::input_budget::{input_budget, ConnectorBudget};
use ideapot_application::{
    connectors_config::ConnectorsConfig,
    handle_membership, handle_open_topic, import_online_material_again, online_sources,
    preview_online_material, register_online_material,
    testkit::{
        commit_memory::MemoryCommitPort,
        connector_stub::{seed_connector_scope, Presented, StubConnectorFetch},
        determinism_fakes::{FakeClock, FakeId},
        inspection::assert_secret_absent,
        log_capture::LogCapture,
    },
    AccessReadPort, Actor, ActorKind, CommandExecutionGuard, CommitBatch, CommitPort,
    CommitReceipt, ConnectorAdmission, ConnectorIssue, ConnectorPorts, ConnectorVersion,
    CredentialProblem, DomainEvent, FetchedBody, IdempotencyKey, MaterialRegistered,
    MembershipAction, MembershipRequest, OnlineFormat, OpenTopicRequest, PortError, Principal,
    TopicAccessSnapshot, TopicWorkbenchService, Uuid, WebFetchOutcome, WorkbenchError,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::connector::{
    ImportOnlineMaterialAgainRequestWire, ImportOnlineMaterialAgainWire, ImportOnlineOutcomeWire,
    OnlineExpectationWire, OnlineMaterialPreviewRequestWire, OnlineMaterialPreviewWire,
    OnlineMaterialReceiptWire, OnlineMaterialRegisterWire,
};
use parking_lot::Mutex;
use tokio::sync::Barrier;

const OWNER: u128 = 1;
const OBSERVER: u128 = 2;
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

const PLAIN_DOC: &str = "http://connector-fake:8090/docs/plain.md";
const AUTH_DOC: &str = "http://auth-docs.connector-fake.test:8090/docs/secret.md";
const OTHER_AUTH_DOC: &str = "http://auth-docs.connector-fake.test:8090/docs/other.md";
const RAW_BODY: &[u8] = b"\xef\xbb\xbf# Secret\r\nSecond line\r\n";
const STORED_BODY: &str = "# Secret\nSecond line\n";
const ETAG: &str = "\"secret-v1\"";

const CREDENTIALS_MISSING: &str = "The connection has no usable credentials";
const ACCESS_DENIED: &str = "The source denied access";
const INVALID_RESPONSE: &str = "The source sent a response that could not be read";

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

/// A fresh value for every test run: `ideapot-planted-<32 hex>`.
fn planted() -> String {
    format!("ideapot-planted-{}", Uuid::new_v4().simple())
}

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

fn invalid(code: MessageCodeWire) -> WorkbenchError {
    WorkbenchError::Invalid(code)
}

fn reason(preview: &OnlineMaterialPreviewWire) -> &str {
    match preview {
        OnlineMaterialPreviewWire::Unconfirmed { reason, .. } => reason,
        other => panic!("expected an unconfirmed preview, got {other:?}"),
    }
}

/// Whether `needle` occurs in `haystack`.
fn contains(haystack: &[u8], needle: &str) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
}

struct Recording {
    store: Arc<MemoryCommitPort>,
    batches: Mutex<Vec<CommitBatch>>,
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

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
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

fn wide() -> ConnectorBudget {
    ConnectorBudget {
        max_concurrent: 64,
        max_concurrent_per_connection: 64,
        max_concurrent_per_member: 64,
        member_fetches_per_window: 10_000,
        member_window_ms: 60_000,
    }
}

struct World {
    store: Arc<MemoryCommitPort>,
    rec: Arc<Recording>,
    stub: Arc<StubConnectorFetch>,
    ids: FakeId,
    clock: Arc<FakeClock>,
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
        let ids = FakeId::new(1_000_000, 1_000);
        let clock = Arc::new(FakeClock::new(NOW_MS));
        let opened = handle_open_topic(
            store.as_ref(),
            &ids,
            clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: id(0xC0DE_0000),
                title: "Credentials".into(),
                purpose: "Keep the secret".into(),
            },
        )
        .await
        .expect("open topic");
        // Both configured connections are granted whole: these tests are not
        // about scopes.
        for (connection, origin) in [
            (
                "fake-auth-docs",
                "http://auth-docs.connector-fake.test:8090",
            ),
            ("fake-docs", "http://connector-fake:8090"),
        ] {
            seed_connector_scope(
                store.as_ref(),
                store.as_ref(),
                opened.topic_id,
                connection,
                origin,
                "/",
            )
            .await;
        }
        let world = Self {
            rec: Arc::new(Recording {
                store: store.clone(),
                batches: Mutex::new(Vec::new()),
            }),
            stub: Arc::new(StubConnectorFetch::new(
                ConnectorsConfig::parse(CONFIG).expect("config"),
            )),
            store,
            ids,
            clock,
            topic: opened.topic_id,
            next_command: AtomicUsize::new(1),
            admission: ConnectorAdmission::new(limits),
        };
        world.membership(OBSERVER, MembershipAction::Admit).await;
        world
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

    fn fetches(&self) -> usize {
        self.stub.calls().len()
    }

    fn reads(&self) -> usize {
        self.stub.credential_reads().len()
    }

    fn events(&self) -> usize {
        self.store.event_count()
    }

    fn batches(&self) -> Vec<CommitBatch> {
        self.rec.batches.lock().clone()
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
        connection: &str,
        address: &str,
        expectation: OnlineExpectationWire,
    ) -> OnlineMaterialRegisterWire {
        OnlineMaterialRegisterWire {
            topic_id: self.topic,
            command_id: self.command(),
            connection: connection.into(),
            address: address.into(),
            title: "Authenticated doc".into(),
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

    fn fetched_expectation() -> OnlineExpectationWire {
        OnlineExpectationWire::Fetched {
            sha256: sha256_hex(STORED_BODY),
        }
    }

    /// The authenticated document served and its secret file installed.
    fn serve(&self, accepted: &[&str], installed: &str) {
        self.stub
            .script(AUTH_DOC, fetched(AUTH_DOC, RAW_BODY, Some(ETAG)));
        self.stub.accept_only(accepted);
        self.stub.set_secret(FILE, installed);
    }

    async fn import(
        &self,
        who: u128,
        material: Uuid,
        expected_version: u64,
    ) -> Result<ImportOnlineMaterialAgainWire, WorkbenchError> {
        import_online_material_again(
            &self.ports(),
            &human(who),
            ImportOnlineMaterialAgainRequestWire {
                topic_id: self.topic,
                command_id: self.command(),
                material_id: material,
                expected_version,
            },
        )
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

    /// Everything stored, as bytes: each event's canonical payload and
    /// debug text, every content write, every receipt and key.
    fn stored(&self) -> Vec<(String, Vec<u8>)> {
        let mut surfaces = Vec::new();
        for recorded in self.store.events() {
            surfaces.push((
                "event payload".to_owned(),
                recorded.header.payload.as_bytes().to_vec(),
            ));
            surfaces.push((
                "event debug".to_owned(),
                format!("{recorded:?}").into_bytes(),
            ));
        }
        for batch in self.batches() {
            for write in &batch.content_writes {
                surfaces.push(("content".to_owned(), write.body.clone().into_bytes()));
            }
            surfaces.push(("receipt".to_owned(), batch.idempotency.result_bytes.clone()));
            surfaces.push(("batch debug".to_owned(), format!("{batch:?}").into_bytes()));
        }
        surfaces
    }
}

fn show(shown: &mut Vec<(String, Vec<u8>)>, place: &str, value: &dyn std::fmt::Debug) {
    shown.push((place.to_owned(), format!("{value:?}").into_bytes()));
}

/// A gate hook that runs `act` once per fetch with the 1-based call number.
fn on_each_fetch(world: &World, act: impl Fn(usize) + Send + Sync + 'static) {
    let count = Arc::new(AtomicUsize::new(0));
    world.stub.on_fetch(Box::new(move || {
        let call = count.fetch_add(1, Ordering::SeqCst) + 1;
        act(call);
        Box::pin(async {}) as Pin<Box<dyn Future<Output = ()> + Send>>
    }));
}

// ── Reading the secret ─────────────────────────────────────────────────────

#[tokio::test]
async fn a_connection_without_credentials_reads_no_secret_and_sends_none() {
    let w = World::new().await;
    w.stub
        .script(PLAIN_DOC, fetched(PLAIN_DOC, RAW_BODY, Some(ETAG)));
    // A file that exists is irrelevant to an `auth: none` connection.
    w.stub.set_secret(FILE, "tokX");
    let preview = w.preview(OWNER, "fake-docs", PLAIN_DOC).await.unwrap();
    assert!(matches!(preview, OnlineMaterialPreviewWire::Fetched { .. }));
    w.register(
        OWNER,
        w.request("fake-docs", PLAIN_DOC, World::fetched_expectation()),
    )
    .await
    .unwrap();
    assert_eq!(w.fetches(), 2);
    assert_eq!(w.reads(), 0);
    assert_eq!(
        w.stub.presented(),
        vec![(Presented::Missing, None), (Presented::Missing, None)]
    );
}

#[tokio::test]
async fn a_bearer_connection_reads_the_file_once_per_fetch_and_registers_like_any_online_material()
{
    let (a, b) = (planted(), planted());
    let w = World::new().await;
    w.serve(&[&a, &b], &a);
    let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    let OnlineMaterialPreviewWire::Fetched { body, sha256, .. } = &preview else {
        panic!("expected a fetched preview, got {preview:?}");
    };
    assert_eq!(body, STORED_BODY);
    assert_eq!(sha256, &sha256_hex(STORED_BODY));
    assert_eq!((w.reads(), w.fetches()), (1, 1));
    assert_eq!(
        w.stub.presented(),
        vec![(Presented::Accepted, Some(a.clone()))]
    );
    // Registration reads again (one read per fetch) and records the same
    // shape of event as an unauthenticated document.
    w.register(
        OWNER,
        w.request("fake-auth-docs", AUTH_DOC, World::fetched_expectation()),
    )
    .await
    .unwrap();
    assert_eq!((w.reads(), w.fetches()), (2, 2));
    // Rotation: the next fetch uses the new value with no restart.
    w.stub.set_secret(FILE, &b);
    w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert_eq!(
        w.stub.presented().last(),
        Some(&(Presented::Accepted, Some(b.clone())))
    );
    assert_eq!(w.stub.credential_reads(), vec![FILE.to_owned(); 3]);
    // The same document on an unauthenticated connection: same event shape.
    w.stub
        .script(PLAIN_DOC, fetched(PLAIN_DOC, RAW_BODY, Some(ETAG)));
    w.register(
        OWNER,
        w.request("fake-docs", PLAIN_DOC, World::fetched_expectation()),
    )
    .await
    .unwrap();
    let events = w.material_events();
    assert_eq!(events.len(), 2);
    let (with, without) = (
        events[0].connector.as_ref().unwrap(),
        events[1].connector.as_ref().unwrap(),
    );
    assert_eq!(with.connection, "fake-auth-docs");
    assert_eq!(with.issue, None);
    // On a connection that authenticates the provider's ETag is not trusted as
    // the version marker: the content digest is.
    assert_eq!(with.version, Some(ConnectorVersion::ContentDigest));
    assert_eq!(without.version, Some(ConnectorVersion::ETag));
    assert_eq!(
        (with.kind, with.boundary, with.format, with.body_sha256),
        (
            without.kind,
            without.boundary,
            without.format,
            without.body_sha256
        )
    );
    assert_eq!(events[0].audience, events[1].audience);
    assert_secret_absent(&[&a, &b], &w.stored());
}

#[tokio::test]
async fn an_unusable_secret_file_is_credentials_missing_and_no_request_is_sent() {
    let w = World::new().await;
    w.serve(&["tokA"], "tokA");
    let problems = [
        None,
        Some(CredentialProblem::NotFound),
        Some(CredentialProblem::OutsideDirectory),
        Some(CredentialProblem::NotRegularFile),
        Some(CredentialProblem::PermissionsTooOpen),
        Some(CredentialProblem::Empty),
        Some(CredentialProblem::TooLarge),
        Some(CredentialProblem::InvalidCharacters),
        Some(CredentialProblem::Unreadable),
    ];
    for problem in problems {
        match problem {
            None => w.stub.remove_secret(FILE),
            Some(problem) => w.stub.break_secret(FILE, problem),
        }
        let events = w.events();
        let batches = w.batches().len();
        let (reads, fetches) = (w.reads(), w.fetches());
        // The preview: one fixed sentence, no request.
        let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
        assert_eq!(reason(&preview), CREDENTIALS_MISSING, "{problem:?}");
        // A registration that expects the document refuses, writing nothing.
        assert_eq!(
            w.register(
                OWNER,
                w.request("fake-auth-docs", AUTH_DOC, World::fetched_expectation())
            )
            .await,
            Err(invalid(MessageCodeWire::OnlineRefetchFailed {
                issue: ConnectorIssueWire::CredentialsMissing
            })),
            "{problem:?}"
        );
        assert_eq!((w.events(), w.batches().len()), (events, batches));
        assert_eq!(w.fetches(), fetches, "no request for {problem:?}");
        assert_eq!(w.reads(), reads + 2, "one read per fetch attempt");
    }
    // Registering as unconfirmed records what the server observed, and only
    // for the registrant.
    w.stub.break_secret(FILE, CredentialProblem::Empty);
    let receipt = w
        .register(
            OWNER,
            w.request(
                "fake-auth-docs",
                AUTH_DOC,
                OnlineExpectationWire::Unconfirmed,
            ),
        )
        .await
        .unwrap();
    assert_eq!(w.fetches(), 0);
    let events = w.material_events();
    assert_eq!(events.len(), 1);
    let connector = events[0].connector.as_ref().unwrap();
    assert_eq!(connector.issue, Some(ConnectorIssue::CredentialsMissing));
    assert_eq!(connector.version, None);
    assert_eq!(connector.body_sha256, None);
    assert_eq!(w.store.content(&events[0].body).as_deref(), Some(""));
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    let online = view.materials[0].online.as_ref().unwrap();
    assert_eq!(online.issue.as_deref(), Some(CREDENTIALS_MISSING));
    assert!(view.materials[0].unconfirmed);
    assert!(w
        .workbench()
        .read(id(OBSERVER), w.topic)
        .await
        .unwrap()
        .materials
        .is_empty());
    // Import again with the file still unusable: a failure, nothing written.
    let events_before = w.events();
    let again = w.import(OWNER, receipt.material_id, 1).await.unwrap();
    assert_eq!(again.outcome, ImportOnlineOutcomeWire::Unconfirmed);
    assert_eq!(again.reason.as_deref(), Some(CREDENTIALS_MISSING));
    assert_eq!(w.events(), events_before);
    assert_eq!(w.fetches(), 0);
    // The operator installs the secret: the next import is a new version.
    w.stub.set_secret(FILE, "tokA");
    let again = w.import(OWNER, receipt.material_id, 1).await.unwrap();
    assert_eq!(again.outcome, ImportOnlineOutcomeWire::Imported);
    assert_eq!(again.version, Some(2));
    assert_eq!(w.fetches(), 1);
}

// ── Denial, rotation and the retry ─────────────────────────────────────────

#[tokio::test]
async fn a_revoked_secret_is_denied_after_one_reread_and_is_not_retried() {
    let (a, b) = (planted(), planted());
    let w = World::new().await;
    // The provider only accepts `b`; the operator's file still holds `a`.
    w.serve(&[&b], &a);
    let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert_eq!(reason(&preview), ACCESS_DENIED);
    assert_eq!(w.reads(), 2, "the first read and one re-read");
    assert_eq!(w.fetches(), 1, "an unchanged value is not retried");
    assert_eq!(
        w.stub.presented(),
        vec![(Presented::Rejected, Some(a.clone()))]
    );
    // A registration as unconfirmed records the observed denial.
    let events = w.events();
    w.register(
        OWNER,
        w.request(
            "fake-auth-docs",
            AUTH_DOC,
            OnlineExpectationWire::Unconfirmed,
        ),
    )
    .await
    .unwrap();
    assert_eq!(w.events(), events + 1);
    assert_eq!(
        w.material_events()[0].connector.as_ref().unwrap().issue,
        Some(ConnectorIssue::AccessDenied)
    );
    // The expected-document registration refuses and writes nothing.
    let events = w.events();
    assert_eq!(
        w.register(
            OWNER,
            w.request("fake-auth-docs", AUTH_DOC, World::fetched_expectation())
        )
        .await,
        Err(invalid(MessageCodeWire::OnlineRefetchFailed {
            issue: ConnectorIssueWire::AccessDenied
        }))
    );
    assert_eq!(w.events(), events);
    assert_secret_absent(&[&a, &b], &w.stored());
}

#[tokio::test]
async fn a_rotation_race_retries_once_with_the_new_value_inside_one_admission_start() {
    let (a, b) = (planted(), planted());
    // Two starts per window: the retry must not be a third.
    let w = World::limited(&ConnectorBudget {
        member_fetches_per_window: 2,
        max_concurrent_per_member: 1,
        ..wide()
    })
    .await;
    w.serve(&[&b], &a);
    let stub = w.stub.clone();
    let rotated = b.clone();
    on_each_fetch(&w, move |call| {
        // The operator installs the new value while the first request is in
        // flight.
        if call == 1 {
            stub.set_secret(FILE, &rotated);
        }
    });
    let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert!(matches!(preview, OnlineMaterialPreviewWire::Fetched { .. }));
    assert_eq!(
        w.stub.presented(),
        vec![
            (Presented::Rejected, Some(a.clone())),
            (Presented::Accepted, Some(b.clone()))
        ]
    );
    assert_eq!(w.stub.auth_counts(), (1, 1, 0));
    assert_eq!(w.reads(), 2);
    // Both attempts fit the one time limit.
    let timeouts = w.stub.timeouts();
    assert_eq!(timeouts.len(), 2);
    assert!(timeouts[1] <= timeouts[0]);
    // The retry took no second window start: a second preview is allowed and
    // the third is refused at once, with nothing read or sent.
    w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    let (reads, fetches) = (w.reads(), w.fetches());
    assert!(w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.is_err());
    assert_eq!((w.reads(), w.fetches()), (reads, fetches));
    // A registration through the same race also succeeds.
    assert_secret_absent(&[&a, &b], &w.stored());
}

#[tokio::test]
async fn the_retry_needs_a_changed_value_and_is_made_at_most_once() {
    let w = World::new().await;
    // The provider accepts nothing, and the operator rotates the file on
    // every request: a loop would never end. Exactly one retry happens.
    w.serve(&[], "tok0");
    let stub = w.stub.clone();
    on_each_fetch(&w, move |call| stub.set_secret(FILE, &format!("tok{call}")));
    let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert_eq!(reason(&preview), ACCESS_DENIED);
    assert_eq!(
        w.stub.presented(),
        vec![
            (Presented::Rejected, Some("tok0".into())),
            (Presented::Rejected, Some("tok1".into()))
        ]
    );
    assert_eq!(w.reads(), 2);

    // An unchanged file is never retried.
    let w = World::new().await;
    w.serve(&["other"], "tok0");
    assert_eq!(
        reason(&w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap()),
        ACCESS_DENIED
    );
    assert_eq!((w.fetches(), w.reads()), (1, 2));

    // A file that vanished or broke while the request was in flight keeps the
    // original observation: denied.
    for broken in [None, Some(CredentialProblem::PermissionsTooOpen)] {
        let w = World::new().await;
        w.serve(&["other"], "tok0");
        let stub = w.stub.clone();
        on_each_fetch(&w, move |_| match broken {
            None => stub.remove_secret(FILE),
            Some(problem) => stub.break_secret(FILE, problem),
        });
        assert_eq!(
            reason(&w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap()),
            ACCESS_DENIED
        );
        assert_eq!((w.fetches(), w.reads()), (1, 2), "{broken:?}");
    }

    // Other failures are never retried, changed value or not.
    let w = World::new().await;
    w.serve(&["tok0"], "tok0");
    w.stub.script(
        AUTH_DOC,
        WebFetchOutcome::Failed(ConnectorIssue::ProviderError),
    );
    let stub = w.stub.clone();
    on_each_fetch(&w, move |_| stub.set_secret(FILE, "tokNew"));
    assert_eq!(
        reason(&w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap()),
        "The source could not be reached or reported an error"
    );
    assert_eq!((w.fetches(), w.reads()), (1, 1));
}

/// Runs `act` on each fetch (1-based call number) and keeps the request in
/// flight for the milliseconds it returns, on the paused test clock.
fn on_each_fetch_for(world: &World, act: impl Fn(usize) -> u64 + Send + Sync + 'static) {
    let count = Arc::new(AtomicUsize::new(0));
    world.stub.on_fetch(Box::new(move || {
        let call = count.fetch_add(1, Ordering::SeqCst) + 1;
        let hold = act(call);
        Box::pin(async move {
            if hold > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(hold)).await;
            }
        }) as Pin<Box<dyn Future<Output = ()> + Send>>
    }));
}

/// One monotonic budget covers the secret reads and both requests, whatever
/// the application clock does (paused tokio time is the only clock here).
#[tokio::test(start_paused = true)]
async fn one_monotonic_budget_covers_the_reads_and_both_requests() {
    let limit = input_budget().web.timeout_ms;
    let elapsed = |started: tokio::time::Instant| started.elapsed().as_millis() as u64;
    // (time the first request holds, backwards clock step, second request hold,
    //  re-read delay): the retry's own limit is what is left.
    for (hold, left) in [(0u64, limit), (1_000, limit - 1_000), (limit - 10, 10)] {
        let w = World::new().await;
        w.serve(&["tokB"], "tokA");
        let stub = w.stub.clone();
        let clock = w.clock.clone();
        on_each_fetch_for(&w, move |call| {
            if call == 1 {
                stub.set_secret(FILE, "tokB");
                // The application clock lies: it goes backwards.
                clock.set_time(NOW_MS - 5_000);
                return hold;
            }
            0
        });
        let started = tokio::time::Instant::now();
        let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
        assert!(
            matches!(preview, OnlineMaterialPreviewWire::Fetched { .. }),
            "{hold}"
        );
        assert_eq!(w.stub.timeouts(), vec![limit, left], "hold {hold}");
        assert!(elapsed(started) <= limit, "hold {hold}");
    }

    // A retry that would run past the limit is cut: a fixed time-out sentence,
    // and the total never exceeds the limit although the clock stalls.
    let w = World::new().await;
    w.serve(&["tokB"], "tokA");
    let stub = w.stub.clone();
    let clock = w.clock.clone();
    on_each_fetch_for(&w, move |call| {
        if call == 1 {
            stub.set_secret(FILE, "tokB");
        }
        clock.set_time(NOW_MS);
        limit / 2 + 500
    });
    let started = tokio::time::Instant::now();
    let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert_eq!(reason(&preview), "The source did not answer in time");
    assert_eq!(w.stub.presented().len(), 2, "the retry was sent and cut");
    assert!(elapsed(started) <= limit);

    // A slow re-read spends the budget: no retry, the denial stands.
    let w = World::new().await;
    w.serve(&["tokB"], "tokA");
    w.stub.slow_reads(&[0, 500]);
    let stub = w.stub.clone();
    on_each_fetch_for(&w, move |_| {
        stub.set_secret(FILE, "tokB");
        limit - 100
    });
    let started = tokio::time::Instant::now();
    let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert_eq!(reason(&preview), ACCESS_DENIED);
    assert_eq!(
        w.stub.presented().len(),
        1,
        "no retry once the budget is spent"
    );
    assert_eq!(w.stub.timeouts(), vec![limit]);
    assert!(elapsed(started) <= limit);

    // A slow first read is the credential problem and sends nothing; a read
    // that eats most of the budget leaves the request only what is left.
    let w = World::new().await;
    w.serve(&["tokA"], "tokA");
    w.stub.slow_reads(&[limit + 500]);
    let started = tokio::time::Instant::now();
    let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert_eq!(reason(&preview), CREDENTIALS_MISSING);
    assert_eq!(w.fetches(), 0);
    assert!(elapsed(started) <= limit);
    let w = World::new().await;
    w.serve(&["tokA"], "tokA");
    w.stub.slow_reads(&[limit - 500]);
    on_each_fetch_for(&w, move |_| 1_000);
    let started = tokio::time::Instant::now();
    let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert_eq!(reason(&preview), "The source did not answer in time");
    assert!(elapsed(started) <= limit);
}

// ── Old values stay forbidden in the retry's response ─────────────────────

#[tokio::test]
async fn a_retry_response_that_reflects_the_old_value_is_invalid_too() {
    let (a, b) = (planted(), planted());
    let w = World::new().await;
    w.serve(&[&b], &a);
    // The retry (with `b`) is answered with a document that carries `a`.
    let stub = w.stub.clone();
    let rotated = b.clone();
    on_each_fetch(&w, move |call| {
        if call == 1 {
            stub.set_secret(FILE, &rotated);
        }
    });
    for (final_address, etag, body) in [
        (
            AUTH_DOC.to_owned(),
            format!("\"{a}\""),
            "# Doc\n".to_owned(),
        ),
        (
            format!("{AUTH_DOC}#{a}"),
            ETAG.to_owned(),
            "# Doc\n".to_owned(),
        ),
        (
            AUTH_DOC.to_owned(),
            ETAG.to_owned(),
            format!("# Doc\n{a}\n"),
        ),
    ] {
        w.stub.script(
            AUTH_DOC,
            fetched(&final_address, body.as_bytes(), Some(&etag)),
        );
        // A fresh file for each case; the hook rotates on the first fetch only.
        w.stub.set_secret(FILE, &a);
        let call = w.stub.presented().len();
        let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
        assert_eq!(reason(&preview), INVALID_RESPONSE, "{final_address} {etag}");
        assert!(w.stub.presented().len() > call);
        // Re-arm the rotation hook for the next case.
        let stub = w.stub.clone();
        let rotated = b.clone();
        on_each_fetch(&w, move |call| {
            if call == 1 {
                stub.set_secret(FILE, &rotated);
            }
        });
    }
    assert_secret_absent(&[&a, &b], &w.stored());
}

// ── Nothing is read before the request is allowed ──────────────────────────

#[tokio::test]
async fn no_secret_is_read_and_no_request_sent_before_authorization_replay_policy_and_admission() {
    let w = World::limited(&ConnectorBudget {
        member_fetches_per_window: 1,
        ..wide()
    })
    .await;
    w.serve(&["tokA"], "tokA");
    let none = |w: &World| (w.reads(), w.fetches());
    // A non-member and a missing topic are the same `not found`.
    let outsider = |address: &'static str| {
        let request = w.request("fake-auth-docs", address, World::fetched_expectation());
        (request, address)
    };
    assert_eq!(
        w.preview(OUTSIDER, "fake-auth-docs", AUTH_DOC).await,
        Err(WorkbenchError::NotFound)
    );
    let (request, _) = outsider(AUTH_DOC);
    assert_eq!(
        w.register(OUTSIDER, request).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(none(&w), (0, 0));
    // Policy refusals: an address outside the connection's origins, another
    // origin's address, an unknown connection, a query, userinfo, a scheme.
    for (connection, address) in [
        ("fake-auth-docs", "http://connector-fake:8090/docs/plain.md"),
        ("fake-auth-docs", "http://evil.test/docs/secret.md"),
        ("no-such-connection", AUTH_DOC),
        (
            "fake-auth-docs",
            "http://auth-docs.connector-fake.test:8090/a?token=x",
        ),
        (
            "fake-auth-docs",
            "http://u:p@auth-docs.connector-fake.test:8090/a",
        ),
        (
            "fake-auth-docs",
            "ftp://auth-docs.connector-fake.test:8090/a",
        ),
        ("fake-auth-docs", ""),
        ("", AUTH_DOC),
    ] {
        assert!(
            w.preview(OWNER, connection, address).await.is_err(),
            "{connection} {address}"
        );
        assert!(w
            .register(
                OWNER,
                w.request(connection, address, OnlineExpectationWire::Unconfirmed)
            )
            .await
            .is_err());
    }
    assert_eq!(
        w.preview(OWNER, "fake-auth-docs", "http://evil.test/x")
            .await,
        Err(invalid(MessageCodeWire::OnlineAddressNotAllowed))
    );
    assert_eq!(none(&w), (0, 0));
    // The first fetch is granted; the member's window is then full, so the
    // next ones are refused at once: no read, no request.
    let request = w.request("fake-auth-docs", AUTH_DOC, World::fetched_expectation());
    let receipt = w.register(OWNER, request.clone()).await.unwrap();
    assert_eq!(none(&w), (1, 1));
    assert!(w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.is_err());
    assert!(w
        .register(
            OWNER,
            w.request(
                "fake-auth-docs",
                OTHER_AUTH_DOC,
                OnlineExpectationWire::Unconfirmed
            )
        )
        .await
        .is_err());
    assert_eq!(none(&w), (1, 1), "admission refusals read nothing");
    // Replay: after the secret is revoked and the file deleted, the same
    // request returns the original receipt with no read and no request.
    w.stub.accept_only(&["tokB"]);
    w.stub.remove_secret(FILE);
    assert_eq!(w.register(OWNER, request.clone()).await.unwrap(), receipt);
    assert_eq!(none(&w), (1, 1));
    assert_eq!(w.material_events().len(), 1);
    // A removed member's replay is `not found`: authorization first.
    let other = World::new().await;
    other.serve(&["tokA"], "tokA");
    let theirs = other.request("fake-auth-docs", AUTH_DOC, World::fetched_expectation());
    other.register(OBSERVER, theirs.clone()).await.unwrap();
    other.membership(OBSERVER, MembershipAction::Remove).await;
    let (reads, fetches) = (other.reads(), other.fetches());
    assert_eq!(
        other.register(OBSERVER, theirs).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        other.preview(OBSERVER, "fake-auth-docs", AUTH_DOC).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!((other.reads(), other.fetches()), (reads, fetches));
    // Import again: a non-member is `not found`, and a material the member
    // cannot see is the same refusal; neither reads.
    let (reads, fetches) = (other.reads(), other.fetches());
    assert_eq!(
        other.import(OUTSIDER, id(42), 1).await,
        Err(WorkbenchError::NotFound)
    );
    assert!(other.import(OWNER, id(42), 1).await.is_err());
    assert_eq!((other.reads(), other.fetches()), (reads, fetches));
}

// ── Concurrent members ─────────────────────────────────────────────────────

#[tokio::test]
async fn concurrent_imports_each_use_one_complete_value_through_a_rotation() {
    let (a, b) = (planted(), planted());
    let w = World::new().await;
    w.serve(&[&a, &b], &a);
    // Both fetches are in flight before the operator rotates the file.
    let barrier = Arc::new(Barrier::new(2));
    let stub = w.stub.clone();
    let rotated = b.clone();
    w.stub.on_fetch(Box::new(move || {
        let barrier = barrier.clone();
        let stub = stub.clone();
        let rotated = rotated.clone();
        Box::pin(async move {
            if barrier.wait().await.is_leader() {
                stub.set_secret(FILE, &rotated);
            }
        }) as Pin<Box<dyn Future<Output = ()> + Send>>
    }));
    let (first, second) = tokio::join!(
        w.preview(OWNER, "fake-auth-docs", AUTH_DOC),
        w.preview(OBSERVER, "fake-auth-docs", AUTH_DOC),
    );
    for preview in [first.unwrap(), second.unwrap()] {
        assert!(matches!(preview, OnlineMaterialPreviewWire::Fetched { .. }));
    }
    // Each fetch read once and presented one complete value, never a mix.
    assert_eq!(w.reads(), 2);
    let presented = w.stub.presented();
    assert_eq!(presented.len(), 2);
    for (verdict, value) in &presented {
        assert_eq!(*verdict, Presented::Accepted);
        let value = value.as_deref().unwrap();
        assert!(value == a || value == b, "a complete value");
    }
    // The next fetch uses the new value.
    w.stub.on_fetch(Box::new(|| {
        Box::pin(async {}) as Pin<Box<dyn Future<Output = ()> + Send>>
    }));
    w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert_eq!(
        w.stub.presented().last(),
        Some(&(Presented::Accepted, Some(b)))
    );
    // Each member's registered material stays theirs.
    w.register(
        OWNER,
        w.request("fake-auth-docs", AUTH_DOC, World::fetched_expectation()),
    )
    .await
    .unwrap();
    assert!(w
        .workbench()
        .read(id(OBSERVER), w.topic)
        .await
        .unwrap()
        .materials
        .is_empty());
}

// ── Echo ───────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_response_that_echoes_the_secret_is_invalid_and_stores_nothing() {
    let a = planted();
    let w = World::new().await;
    w.serve(&[&a], &a);
    // The control: without echo the same fetch succeeds.
    assert!(matches!(
        w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap(),
        OnlineMaterialPreviewWire::Fetched { .. }
    ));
    // Body echo.
    w.stub.echo_secret(true);
    let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert_eq!(reason(&preview), INVALID_RESPONSE);
    let events = w.events();
    assert_eq!(
        w.register(
            OWNER,
            w.request("fake-auth-docs", AUTH_DOC, World::fetched_expectation())
        )
        .await,
        Err(invalid(MessageCodeWire::OnlineRefetchFailed {
            issue: ConnectorIssueWire::InvalidResponse
        }))
    );
    assert_eq!(w.events(), events);
    // ETag and final-address echo.
    w.stub.echo_secret(false);
    for (address, etag) in [
        (AUTH_DOC.to_owned(), format!("\"{a}\"")),
        (format!("{AUTH_DOC}#{a}"), ETAG.to_owned()),
    ] {
        w.stub
            .script(AUTH_DOC, fetched(&address, RAW_BODY, Some(&etag)));
        let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
        assert_eq!(reason(&preview), INVALID_RESPONSE, "{address} {etag}");
    }
    // A registration as unconfirmed records the observed invalid response.
    w.register(
        OWNER,
        w.request(
            "fake-auth-docs",
            AUTH_DOC,
            OnlineExpectationWire::Unconfirmed,
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        w.material_events()[0].connector.as_ref().unwrap().issue,
        Some(ConnectorIssue::InvalidResponse)
    );
    assert_secret_absent(&[&a], &w.stored());
    // A token that merely resembles the secret is not an echo.
    let near = format!("{}x", &a[..a.len() - 1]);
    w.stub.script(
        AUTH_DOC,
        fetched(AUTH_DOC, format!("# {near}\n").as_bytes(), Some(ETAG)),
    );
    assert!(matches!(
        w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap(),
        OnlineMaterialPreviewWire::Fetched { .. }
    ));
}

// ── Digests, sources and surfaces ──────────────────────────────────────────

/// The documented registration digest written out by hand.
fn register_oracle(topic: Uuid, connection: &str, address: &str, tail: &[u8]) -> [u8; 32] {
    let mut bytes = b"online-material-v1".to_vec();
    bytes.extend_from_slice(topic.as_bytes());
    for text in [connection, address, "Authenticated doc"] {
        bytes.extend_from_slice(&(text.len() as u64).to_be_bytes());
        bytes.extend_from_slice(text.as_bytes());
    }
    bytes.extend_from_slice(tail);
    Sha256::digest(&bytes).into()
}

fn import_oracle(topic: Uuid, material: Uuid, version: u64) -> [u8; 32] {
    let mut bytes = b"online-import-again-v1".to_vec();
    bytes.extend_from_slice(topic.as_bytes());
    bytes.extend_from_slice(material.as_bytes());
    bytes.extend_from_slice(&version.to_be_bytes());
    Sha256::digest(&bytes).into()
}

#[tokio::test]
async fn the_request_digests_do_not_depend_on_the_secret() {
    let (a, b) = (planted(), planted());
    let w = World::new().await;
    // The same registration request with `a`, then `b`, then no usable file.
    let mut fetched_tail = vec![0x00];
    fetched_tail.extend_from_slice(&Sha256::digest(STORED_BODY.as_bytes()));
    w.serve(&[&a, &b], &a);
    w.register(
        OWNER,
        w.request("fake-auth-docs", AUTH_DOC, World::fetched_expectation()),
    )
    .await
    .unwrap();
    w.stub.set_secret(FILE, &b);
    w.register(
        OWNER,
        w.request("fake-auth-docs", AUTH_DOC, World::fetched_expectation()),
    )
    .await
    .unwrap();
    w.stub.remove_secret(FILE);
    let missing = w
        .register(
            OWNER,
            w.request(
                "fake-auth-docs",
                AUTH_DOC,
                OnlineExpectationWire::Unconfirmed,
            ),
        )
        .await
        .unwrap();
    let batches = w.batches();
    let digests: Vec<[u8; 32]> = batches
        .iter()
        .map(|batch| batch.idempotency.request_digest)
        .collect();
    let with_secret = register_oracle(w.topic, "fake-auth-docs", AUTH_DOC, &fetched_tail);
    assert_eq!(digests[..2], [with_secret, with_secret]);
    assert_eq!(
        digests[2],
        register_oracle(w.topic, "fake-auth-docs", AUTH_DOC, &[0x01])
    );
    // Import again of the credentials-missing material, then after rotation.
    w.stub.set_secret(FILE, &a);
    w.import(OWNER, missing.material_id, 1).await.unwrap();
    let digest = w.batches().last().unwrap().idempotency.request_digest;
    assert_eq!(digest, import_oracle(w.topic, missing.material_id, 1));
    // A denied import writes no batch at all.
    w.stub.remove_secret(FILE);
    let second = w
        .register(
            OWNER,
            w.request(
                "fake-auth-docs",
                OTHER_AUTH_DOC,
                OnlineExpectationWire::Unconfirmed,
            ),
        )
        .await
        .unwrap();
    w.stub.set_secret(FILE, &a);
    w.stub.accept_only(&[&b]);
    let batches = w.batches().len();
    let denied = w.import(OWNER, second.material_id, 1).await.unwrap();
    assert_eq!(denied.reason.as_deref(), Some(ACCESS_DENIED));
    assert_eq!(w.batches().len(), batches);
}

#[tokio::test]
async fn the_sources_list_carries_no_auth_scheme_or_secret_file_name() {
    let w = World::new().await;
    let sources = online_sources(&w.ports(), &human(OWNER), w.topic)
        .await
        .unwrap();
    let text = serde_json::to_string(&sources).unwrap();
    assert!(text.contains("fake-auth-docs"), "{text}");
    assert!(text.contains("Fake authenticated docs"), "{text}");
    for hidden in ["\"auth\"", "bearer", "secret", FILE, "allow_http"] {
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
    assert!(!format!("{sources:?}").contains(FILE));
}

#[tokio::test(flavor = "current_thread")]
async fn the_secret_reaches_no_record_response_error_log_or_span_on_any_path() {
    let capture = LogCapture::start();
    let (a, b) = (planted(), planted());
    let w = World::new().await;
    let mut shown: Vec<(String, Vec<u8>)> = Vec::new();
    // Success.
    w.serve(&[&a, &b], &a);
    let ok = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert!(matches!(ok, OnlineMaterialPreviewWire::Fetched { .. }));
    show(&mut shown, "success preview", &ok);
    let receipt = w
        .register(
            OWNER,
            w.request("fake-auth-docs", AUTH_DOC, World::fetched_expectation()),
        )
        .await
        .unwrap();
    show(&mut shown, "receipt", &receipt);
    // Denial with a rotated retry that also succeeds.
    w.stub.accept_only(&[&b]);
    let stub = w.stub.clone();
    let rotated = b.clone();
    on_each_fetch(&w, move |call| {
        if call == 1 {
            stub.set_secret(FILE, &rotated);
        }
    });
    show(
        &mut shown,
        "retried preview",
        &w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap(),
    );
    // Revoked: denied, then recorded as unconfirmed.
    w.stub.on_fetch(Box::new(|| {
        Box::pin(async {}) as Pin<Box<dyn Future<Output = ()> + Send>>
    }));
    w.stub.accept_only(&["someone-else"]);
    let denied = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert_eq!(reason(&denied), ACCESS_DENIED);
    show(&mut shown, "denied preview", &denied);
    let unconfirmed = w
        .register(
            OWNER,
            w.request(
                "fake-auth-docs",
                AUTH_DOC,
                OnlineExpectationWire::Unconfirmed,
            ),
        )
        .await
        .unwrap();
    show(&mut shown, "unconfirmed receipt", &unconfirmed);
    // Echo.
    w.stub.accept_only(&[&b]);
    w.stub.echo_secret(true);
    let echoed = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert_eq!(reason(&echoed), INVALID_RESPONSE);
    show(&mut shown, "echo preview", &echoed);
    show(
        &mut shown,
        "echo refusal",
        &w.register(
            OWNER,
            w.request("fake-auth-docs", AUTH_DOC, World::fetched_expectation()),
        )
        .await,
    );
    w.stub.echo_secret(false);
    // Missing file.
    w.stub.remove_secret(FILE);
    let missing = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert_eq!(reason(&missing), CREDENTIALS_MISSING);
    show(&mut shown, "missing preview", &missing);
    let late = w.import(OWNER, unconfirmed.material_id, 1).await.unwrap();
    show(&mut shown, "import answer", &late);
    // The reads a member can make.
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    shown.push(("topic read".to_owned(), serde_json::to_vec(&view).unwrap()));
    let detail = w
        .workbench()
        .material(id(OWNER), w.topic, unconfirmed.material_id, None)
        .await
        .unwrap();
    shown.push((
        "material read".to_owned(),
        serde_json::to_vec(&detail).unwrap(),
    ));
    // Non-empty, expected content on each surface before any absence check.
    let read_text = String::from_utf8(shown.last().unwrap().1.clone()).unwrap();
    assert!(read_text.contains(CREDENTIALS_MISSING) || read_text.contains(ACCESS_DENIED));
    assert!(String::from_utf8_lossy(&shown[shown.len() - 2].1).contains("Authenticated doc"));
    assert!(w
        .stored()
        .iter()
        .any(|(_, bytes)| contains(bytes, "AccessDenied")));
    // The log and span capture is live: the commands logged their labels.
    let logs = capture.text();
    assert!(logs.contains("PreviewOnlineMaterial"), "{logs}");
    assert!(logs.contains("RegisterOnlineMaterial"), "{logs}");
    assert!(logs.contains("ImportOnlineMaterialAgain"), "{logs}");
    shown.push(("log and span".to_owned(), logs.into_bytes()));
    shown.extend(w.stored());
    assert_secret_absent(&[&a, &b], &shown);
    // The independent check that the absence test can fail: the scan finds
    // a secret it is shown.
    let probe = [("probe".to_owned(), a.clone().into_bytes())];
    let found = std::panic::catch_unwind(|| assert_secret_absent(&[&a], &probe));
    assert!(found.is_err(), "the scan must see a planted value");
}

// ── Admission counts a missing secret as a start ──────────────────────────

#[tokio::test]
async fn a_missing_secret_still_counts_as_an_admitted_start() {
    let w = World::limited(&ConnectorBudget {
        member_fetches_per_window: 1,
        ..wide()
    })
    .await;
    w.serve(&["tokA"], "tokA");
    w.stub.remove_secret(FILE);
    let first = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
    assert_eq!(reason(&first), CREDENTIALS_MISSING);
    assert_eq!((w.reads(), w.fetches()), (1, 0));
    // The window holds that start: the next one is refused before any read.
    assert!(w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.is_err());
    assert_eq!((w.reads(), w.fetches()), (1, 0));
}

// ── Import again: the digest ignores the secret in all three states ───────

#[tokio::test]
async fn the_import_digest_is_the_same_with_either_secret_or_none() {
    let (a, b) = (planted(), planted());
    let w = World::new().await;
    // Two unconfirmed materials (no file), imported with `a` and with `b`.
    w.stub
        .script(AUTH_DOC, fetched(AUTH_DOC, RAW_BODY, Some(ETAG)));
    w.stub.accept_only(&[&a, &b]);
    let mut materials = Vec::new();
    for path in [AUTH_DOC, OTHER_AUTH_DOC] {
        w.stub.script(path, fetched(path, RAW_BODY, Some(ETAG)));
        w.stub.remove_secret(FILE);
        let receipt = w
            .register(
                OWNER,
                w.request("fake-auth-docs", path, OnlineExpectationWire::Unconfirmed),
            )
            .await
            .unwrap();
        materials.push(receipt.material_id);
    }
    // Missing: the import fails and writes no batch.
    let batches = w.batches().len();
    let missing = w.import(OWNER, materials[0], 1).await.unwrap();
    assert_eq!(missing.reason.as_deref(), Some(CREDENTIALS_MISSING));
    assert_eq!(w.batches().len(), batches);
    // With `a`, then with `b`: each batch digest is the hand-written layout.
    w.stub.set_secret(FILE, &a);
    let request_a = ImportOnlineMaterialAgainRequestWire {
        topic_id: w.topic,
        command_id: w.command(),
        material_id: materials[0],
        expected_version: 1,
    };
    let done_a = import_online_material_again(&w.ports(), &human(OWNER), request_a.clone())
        .await
        .unwrap();
    assert_eq!(
        w.batches().last().unwrap().idempotency.request_digest,
        import_oracle(w.topic, materials[0], 1)
    );
    w.stub.set_secret(FILE, &b);
    w.import(OWNER, materials[1], 1).await.unwrap();
    assert_eq!(
        w.batches().last().unwrap().idempotency.request_digest,
        import_oracle(w.topic, materials[1], 1)
    );
    // The same request replays after the file is gone and the value revoked.
    w.stub.remove_secret(FILE);
    w.stub.accept_only(&["someone-else"]);
    let (reads, fetches) = (w.reads(), w.fetches());
    assert_eq!(
        import_online_material_again(&w.ports(), &human(OWNER), request_a)
            .await
            .unwrap(),
        done_a
    );
    assert_eq!((w.reads(), w.fetches()), (reads, fetches));
}

#[tokio::test]
async fn encoded_reflections_in_the_etag_or_address_are_invalid_and_near_misses_are_not() {
    let a = planted();
    let w = World::new().await;
    w.serve(&[&a], &a);
    let forms = ideapot_application::secret_forms(&a);
    assert!(forms.len() >= 10, "every encoding is enumerated");
    for form in &forms {
        for (address, etag) in [
            (AUTH_DOC.to_owned(), format!("\"{form}\"")),
            (format!("{AUTH_DOC}#{form}"), ETAG.to_owned()),
        ] {
            w.stub
                .script(AUTH_DOC, fetched(&address, RAW_BODY, Some(&etag)));
            let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
            assert_eq!(reason(&preview), INVALID_RESPONSE, "{form}");
        }
    }
    // Near misses (the last character changed) are ordinary values.
    for form in &forms {
        let mut near = form.clone();
        near.replace_range(form.len() / 2..form.len() / 2 + 1, "~");
        let address = format!("{AUTH_DOC}#{near}");
        w.stub.script(
            AUTH_DOC,
            fetched(&address, RAW_BODY, Some(&format!("\"{near}\""))),
        );
        let preview = w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap();
        assert!(
            matches!(preview, OnlineMaterialPreviewWire::Fetched { .. }),
            "{near}"
        );
    }
    // A body is judged verbatim only (transformed body echoes are deferred).
    let hex = &forms[1];
    w.stub.script(
        AUTH_DOC,
        fetched(AUTH_DOC, format!("# Doc\n{hex}\n").as_bytes(), Some(ETAG)),
    );
    assert!(matches!(
        w.preview(OWNER, "fake-auth-docs", AUTH_DOC).await.unwrap(),
        OnlineMaterialPreviewWire::Fetched { .. }
    ));
}

// ── A member removed during the fetch gets nothing ────────────────────────

#[tokio::test]
async fn a_member_removed_while_the_fetch_is_pending_receives_no_preview() {
    for failing in [false, true] {
        let w = World::new().await;
        if failing {
            w.stub
                .script(PLAIN_DOC, WebFetchOutcome::Failed(ConnectorIssue::NotFound));
        } else {
            w.stub
                .script(PLAIN_DOC, fetched(PLAIN_DOC, RAW_BODY, Some(ETAG)));
        }
        // The control: while still a member, the observer gets the preview.
        assert!(w.preview(OBSERVER, "fake-docs", PLAIN_DOC).await.is_ok());
        // The owner removes the observer while the next fetch is in flight.
        let (store, clock, topic) = (w.store.clone(), w.clock.clone(), w.topic);
        w.stub.on_fetch(Box::new(move || {
            let (store, clock) = (store.clone(), clock.clone());
            Box::pin(async move {
                handle_membership(
                    store.as_ref(),
                    store.clone(),
                    &FakeId::new(7_000_000, 7_000),
                    clock.as_ref(),
                    &human(OWNER),
                    MembershipRequest {
                        command_id: Uuid::now_v7(),
                        topic_id: topic,
                        member_id: id(OBSERVER),
                        action: MembershipAction::Remove,
                    },
                )
                .await
                .unwrap();
            }) as Pin<Box<dyn Future<Output = ()> + Send>>
        }));
        let fetches = w.fetches();
        assert_eq!(
            w.preview(OBSERVER, "fake-docs", PLAIN_DOC).await,
            Err(WorkbenchError::NotFound),
            "unconfirmed variant: {failing}"
        );
        assert_eq!(w.fetches(), fetches + 1, "the fetch did happen");
    }
}

// ── A credential in the member's own address is a policy refusal ──────────

#[tokio::test]
async fn an_address_that_carries_the_credential_is_refused_before_any_request() {
    let a = planted();
    let w = World::new().await;
    w.serve(&[&a], &a);
    let events = w.events();
    let forms = ideapot_application::secret_forms(&a);
    for form in &forms {
        let address = format!("http://auth-docs.connector-fake.test:8090/docs/{form}");
        assert_eq!(
            w.preview(OWNER, "fake-auth-docs", &address).await,
            Err(invalid(MessageCodeWire::OnlineAddressNotAllowed)),
            "{form}"
        );
        assert_eq!(
            w.register(
                OWNER,
                w.request(
                    "fake-auth-docs",
                    &address,
                    OnlineExpectationWire::Unconfirmed
                )
            )
            .await,
            Err(invalid(MessageCodeWire::OnlineAddressNotAllowed)),
            "{form}"
        );
    }
    assert_eq!(w.fetches(), 0);
    assert_eq!(w.events(), events);
    assert!(w.material_events().is_empty());
    assert!(w
        .batches()
        .iter()
        .all(|batch| batch.content_writes.is_empty()
            || batch
                .content_writes
                .iter()
                .all(|write| !write.body.contains(&a))));
    assert_secret_absent(&[&a], &w.stored());
}
