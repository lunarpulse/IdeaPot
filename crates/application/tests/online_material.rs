// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Online material against the in-memory ledger and the stub fetch port:
//! the allowed sources, the no-write preview, and the register command with
//! its re-fetch and SHA-256 equality, authorization before replay, atomic
//! commit, registrant-only audience, unconfirmed materials, malformed stored
//! sources and every refusal making no port call or no write.

use ideapot_wire::ConnectorIssueWire;
use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::{
    canonicalize,
    connectors_config::ConnectorsConfig,
    handle_membership, handle_open_topic, handle_workbench, online_sources,
    preview_online_material, register_online_material,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        connector_stub::{open_admission, seed_connector_scope, StubConnectorFetch},
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::contains_uuid,
    },
    AccessReadPort, Actor, ActorKind, CommandExecutionGuard, CommitBatch, CommitPort,
    CommitReceipt, ConnectorAdmission, ConnectorIssue, ConnectorKind, ConnectorPorts,
    ConnectorSource, ConnectorVersion, ContentRef, ContentWrite, DomainEvent,
    ExpectedStreamVersion, FetchedBody, IdPort, IdempotencyKey, IdempotencyRecord,
    MaterialAudience, MaterialRegistered, MembershipAction, MembershipRequest, OnlineFormat,
    OpenTopicRequest, PortError, Principal, RecordedDomainEvent, SourceBoundary,
    TopicAccessSnapshot, TopicWorkbenchService, Uuid, WebFetchOutcome, WorkbenchError,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    connector::{
        OnlineExpectationWire, OnlineMaterialPreviewRequestWire, OnlineMaterialPreviewWire,
        OnlineMaterialReceiptWire, OnlineMaterialRegisterWire,
    },
    workbench::{WorkbenchActionWire, WorkbenchCommandWire},
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
const OBSERVER: u128 = 2;
const OUTSIDER: u128 = 99;
const NOW_MS: i64 = 1_700_000_000_000;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "auth": {"scheme": "none"}, "origins": ["http://connector-fake:8090"] },
  { "id": "fake-public", "kind": "web", "label": "Fake public web", "boundary": "public_web",
    "network": "public", "auth": {"scheme": "none"}, "origins": ["http://public-web.connector-fake.test:8090"] } ] }"#;

const DOC: &str = "http://connector-fake:8090/docs/tracer.md";
const PLAIN: &str = "http://connector-fake:8090/docs/plain.txt";
const RAW_BODY: &[u8] = b"\xef\xbb\xbf# Tracer\r\nSecond line\r\n";
/// `RAW_BODY` normalized: BOM removed, `\r\n` to `\n`.
const STORED_BODY: &str = "# Tracer\nSecond line\n";
const ETAG: &str = "\"tracer-v1\"";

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

/// Delegates to the store, counting every port call and keeping each batch.
struct Recording {
    store: Arc<MemoryCommitPort>,
    calls: AtomicUsize,
    batches: Mutex<Vec<CommitBatch>>,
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

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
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

/// The owner's topic with the observer admitted, the outsider unknown.
struct World {
    store: Arc<MemoryCommitPort>,
    rec: Arc<Recording>,
    stub: Arc<StubConnectorFetch>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    next_command: AtomicUsize,
    admission: ConnectorAdmission,
    /// The grant of `fake-docs`, whole origin.
    grant: Uuid,
}

impl World {
    async fn new() -> Self {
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
                title: "Online".into(),
                purpose: "Fetch the document".into(),
            },
        )
        .await
        .expect("open topic");
        // Both configured connections are granted whole: these tests are not
        // about scopes, and the scope tests live in `connector_scope`.
        let grant = seed_connector_scope(
            store.as_ref(),
            store.as_ref(),
            opened.topic_id,
            "fake-docs",
            "http://connector-fake:8090",
            "/",
        )
        .await;
        seed_connector_scope(
            store.as_ref(),
            store.as_ref(),
            opened.topic_id,
            "fake-public",
            "http://public-web.connector-fake.test:8090",
            "/",
        )
        .await;
        let world = Self {
            rec: Arc::new(Recording {
                store: store.clone(),
                calls: AtomicUsize::new(0),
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
            admission: open_admission(),
            grant,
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

    fn port_calls(&self) -> usize {
        self.rec.calls.load(Ordering::SeqCst)
    }

    fn fetches(&self) -> usize {
        self.stub.calls().len()
    }

    fn batches(&self) -> Vec<CommitBatch> {
        self.rec.batches.lock().clone()
    }

    async fn sources(&self, who: Principal) -> Result<Vec<String>, WorkbenchError> {
        online_sources(&self.ports(), &who, self.topic)
            .await
            .map(|sources| sources.sources.into_iter().map(|s| s.connection).collect())
    }

    async fn preview(
        &self,
        who: Principal,
        connection: &str,
        address: &str,
    ) -> Result<OnlineMaterialPreviewWire, WorkbenchError> {
        preview_online_material(
            &self.ports(),
            &who,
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
        command_id: Uuid,
        address: &str,
        title: &str,
        expectation: OnlineExpectationWire,
    ) -> OnlineMaterialRegisterWire {
        OnlineMaterialRegisterWire {
            topic_id: self.topic,
            command_id,
            connection: "fake-docs".into(),
            address: address.into(),
            title: title.into(),
            expectation,
        }
    }

    async fn register(
        &self,
        who: Principal,
        request: OnlineMaterialRegisterWire,
    ) -> Result<OnlineMaterialReceiptWire, WorkbenchError> {
        register_online_material(&self.ports(), &who, request).await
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
}

fn expectation(sha: &str) -> OnlineExpectationWire {
    OnlineExpectationWire::Fetched { sha256: sha.into() }
}

#[tokio::test]
async fn sources_list_the_configured_connections_to_members_only() {
    let w = World::new().await;
    assert_eq!(
        w.sources(human(OBSERVER)).await.unwrap(),
        ["fake-docs", "fake-public"]
    );
    let listed = online_sources(&w.ports(), &human(OWNER), w.topic)
        .await
        .unwrap();
    assert_eq!(listed.sources[0].label, "Fake team docs");
    assert_eq!(listed.sources[0].boundary, "Connection-internal document");
    assert_eq!(
        listed.sources[0].allowed_prefixes,
        ["http://connector-fake:8090/"]
    );
    assert_eq!(listed.sources[1].boundary, "Public web");
    assert_eq!(
        w.sources(human(OUTSIDER)).await,
        Err(WorkbenchError::NotFound)
    );
    let missing = online_sources(&w.ports(), &human(OWNER), id(12345)).await;
    assert_eq!(missing, Err(WorkbenchError::NotFound));
    assert_eq!(
        online_sources(
            &w.ports(),
            &Principal {
                actor: Actor {
                    kind: ActorKind::Human,
                    id: "not-a-uuid".into()
                }
            },
            w.topic
        )
        .await,
        Err(WorkbenchError::NotFound)
    );
    // An unconfigured deployment lists nothing.
    let empty = StubConnectorFetch::new(ConnectorsConfig::empty());
    let ports = ConnectorPorts {
        fetch: &empty,
        ..w.ports()
    };
    assert!(online_sources(&ports, &human(OWNER), w.topic)
        .await
        .unwrap()
        .sources
        .is_empty());
    assert_eq!(w.fetches(), 0);
}

#[tokio::test]
async fn preview_shows_what_would_be_stored_and_writes_nothing() {
    let w = World::new().await;
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let events = w.store.event_count();
    let preview = w.preview(human(OBSERVER), "fake-docs", DOC).await.unwrap();
    let OnlineMaterialPreviewWire::Fetched {
        address,
        final_address,
        source,
        boundary,
        collected_at_micros,
        version_kind,
        version,
        sha256,
        format,
        size_bytes,
        chars,
        body,
    } = preview
    else {
        panic!("fetched preview");
    };
    assert_eq!(address, DOC);
    assert_eq!(final_address, None);
    assert_eq!(source, "Fake team docs");
    assert_eq!(boundary, "Connection-internal document");
    assert_eq!(collected_at_micros, NOW_MS * 1000);
    assert_eq!(version_kind, "ETag");
    assert_eq!(version.as_deref(), Some(ETAG));
    assert_eq!(body, STORED_BODY);
    assert_eq!(sha256, sha256_hex(STORED_BODY));
    assert_eq!(format, "Markdown");
    assert_eq!(size_bytes, RAW_BODY.len() as u64);
    assert_eq!(chars, STORED_BODY.chars().count() as u64);
    assert_eq!(w.fetches(), 1);
    assert_eq!(w.stub.calls(), [DOC]);
    // No event, no commit, no receipt.
    assert_eq!(w.store.event_count(), events);
    assert!(w.batches().is_empty());
    assert!(w.material_events().is_empty());
}

#[tokio::test]
async fn preview_without_an_etag_versions_by_content_digest_and_shows_redirects() {
    let w = World::new().await;
    w.stub.script(
        PLAIN,
        WebFetchOutcome::Fetched(FetchedBody {
            final_address: "http://connector-fake:8090/docs/final.txt".into(),
            format: OnlineFormat::PlainText,
            bytes: b"plain text\n".to_vec(),
            etag: None,
        }),
    );
    let OnlineMaterialPreviewWire::Fetched {
        final_address,
        version_kind,
        version,
        format,
        ..
    } = w.preview(human(OWNER), "fake-docs", PLAIN).await.unwrap()
    else {
        panic!("fetched preview");
    };
    assert_eq!(
        final_address.as_deref(),
        Some("http://connector-fake:8090/docs/final.txt")
    );
    assert_eq!(version_kind, "content digest");
    assert_eq!(version, None);
    assert_eq!(format, "Plain text");
}

#[tokio::test]
async fn a_failed_fetch_previews_as_unconfirmed_with_its_reason() {
    let w = World::new().await;
    for (issue, reason) in [
        (
            ConnectorIssue::TimedOut,
            "The source did not answer in time",
        ),
        (
            ConnectorIssue::TooLarge,
            "The document exceeds the size limit",
        ),
        (
            ConnectorIssue::UnsupportedFormat,
            "The document is not plain text or Markdown",
        ),
        (ConnectorIssue::AccessDenied, "The source denied access"),
        (
            ConnectorIssue::NotFound,
            "The source has no document at this address",
        ),
        (ConnectorIssue::RateLimited, "The source asked to slow down"),
        (
            ConnectorIssue::ProviderError,
            "The source could not be reached or reported an error",
        ),
        (
            ConnectorIssue::InvalidResponse,
            "The source sent a response that could not be read",
        ),
    ] {
        w.stub.script(DOC, WebFetchOutcome::Failed(issue));
        let preview = w.preview(human(OWNER), "fake-docs", DOC).await.unwrap();
        assert_eq!(
            preview,
            OnlineMaterialPreviewWire::Unconfirmed {
                address: DOC.into(),
                source: "Fake team docs".into(),
                boundary: "Connection-internal document".into(),
                collected_at_micros: NOW_MS * 1000,
                reason: reason.into(),
            }
        );
    }
    // A fetched body that cannot be normalized is an unconfirmed preview too,
    // never an empty or partial document.
    for (bytes, reason) in [
        (
            &b"\xff\xfe\x00"[..],
            "The source sent a response that could not be read",
        ),
        (b"", "The source sent a response that could not be read"),
        (
            b"  \r\n",
            "The source sent a response that could not be read",
        ),
        (b"a\x00b", "The document is not plain text or Markdown"),
    ] {
        w.stub.script(DOC, fetched(DOC, bytes, None));
        let OnlineMaterialPreviewWire::Unconfirmed { reason: shown, .. } =
            w.preview(human(OWNER), "fake-docs", DOC).await.unwrap()
        else {
            panic!("unconfirmed preview");
        };
        assert_eq!(shown, reason);
    }
    let long = "é".repeat(200_001);
    w.stub.script(DOC, fetched(DOC, long.as_bytes(), None));
    let OnlineMaterialPreviewWire::Unconfirmed { reason, .. } =
        w.preview(human(OWNER), "fake-docs", DOC).await.unwrap()
    else {
        panic!("unconfirmed preview");
    };
    assert_eq!(reason, "The document exceeds the size limit");
    assert!(w.batches().is_empty());
}

#[tokio::test]
async fn refusals_make_no_fetch_and_say_the_same_thing() {
    let w = World::new().await;
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let long = format!("http://connector-fake:8090/{}", "a".repeat(2048));
    let cases: Vec<(&str, String, MessageCodeWire)> = vec![
        (
            "",
            DOC.into(),
            MessageCodeWire::Choose {
                field: RefusalFieldWire::OnlineSource,
            },
        ),
        (
            "fake-docs",
            String::new(),
            MessageCodeWire::Required {
                field: RefusalFieldWire::OnlineAddress,
            },
        ),
        (
            "fake-docs",
            "   ".into(),
            MessageCodeWire::Required {
                field: RefusalFieldWire::OnlineAddress,
            },
        ),
        (
            "fake-docs",
            format!("{DOC}\u{7}"),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::OnlineAddress,
            },
        ),
        (
            "fake-docs",
            format!(" {DOC}\n"),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::OnlineAddress,
            },
        ),
        (
            "fake-docs",
            long,
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::OnlineAddress,
                limit: 2048,
            },
        ),
        (
            "fake-docs",
            "docs/tracer.md".into(),
            MessageCodeWire::OnlineAddressNotAbsolute,
        ),
        (
            "fake-docs",
            "/docs/tracer.md".into(),
            MessageCodeWire::OnlineAddressNotAbsolute,
        ),
        (
            "fake-docs",
            "http://u:p@connector-fake:8090/x".into(),
            MessageCodeWire::OnlineAddressUserinfo,
        ),
        (
            "fake-docs",
            format!("{DOC}?token=SECRET"),
            MessageCodeWire::OnlineAddressQuery,
        ),
        // Policy refusals all say the same thing.
        (
            "fake-docs",
            "http://other.test:8090/x".into(),
            MessageCodeWire::OnlineAddressNotAllowed,
        ),
        (
            "fake-docs",
            "ftp://connector-fake:8090/x".into(),
            MessageCodeWire::OnlineAddressNotAllowed,
        ),
        (
            "fake-docs",
            "file:///etc/passwd".into(),
            MessageCodeWire::OnlineAddressNotAllowed,
        ),
        (
            "fake-docs",
            "http://127.0.0.1:8090/x".into(),
            MessageCodeWire::OnlineAddressNotAllowed,
        ),
        (
            "fake-docs",
            "http://169.254.169.254/latest/meta-data/".into(),
            MessageCodeWire::OnlineAddressNotAllowed,
        ),
        (
            "fake-docs",
            "http://connector-fake:8091/x".into(),
            MessageCodeWire::OnlineAddressNotAllowed,
        ),
        (
            "fake-docs",
            "https://connector-fake:8090/x".into(),
            MessageCodeWire::OnlineAddressNotAllowed,
        ),
        (
            "fake-public",
            DOC.into(),
            MessageCodeWire::OnlineAddressNotAllowed,
        ),
        (
            "missing",
            DOC.into(),
            MessageCodeWire::OnlineAddressNotAllowed,
        ),
        (
            "FAKE-DOCS",
            DOC.into(),
            MessageCodeWire::OnlineAddressNotAllowed,
        ),
    ];
    for (connection, address, sentence) in cases {
        let shown = w
            .preview(human(OWNER), connection, &address)
            .await
            .unwrap_err();
        assert_eq!(shown, invalid(sentence), "{connection} {address:?}");
        assert!(!shown.to_string().contains("SECRET"));
        let register = w
            .register(
                human(OWNER),
                OnlineMaterialRegisterWire {
                    connection: connection.into(),
                    ..w.request(
                        w.command(),
                        &address,
                        "Title",
                        expectation(&sha256_hex("x")),
                    )
                },
            )
            .await
            .unwrap_err();
        assert_eq!(
            register,
            invalid(sentence),
            "register {connection} {address:?}"
        );
    }
    assert_eq!(w.fetches(), 0, "no refusal reached the port");
    assert!(w.batches().is_empty());
    assert!(w.material_events().is_empty());
}

#[tokio::test]
async fn a_port_refusal_is_the_policy_sentence_and_never_unconfirmed() {
    let w = World::new().await;
    w.stub.script(DOC, WebFetchOutcome::Refused);
    assert_eq!(
        w.preview(human(OWNER), "fake-docs", DOC).await,
        Err(invalid(MessageCodeWire::OnlineAddressNotAllowed))
    );
    for expectation in [
        OnlineExpectationWire::Unconfirmed,
        expectation(&sha256_hex("x")),
    ] {
        assert_eq!(
            w.register(
                human(OWNER),
                w.request(w.command(), DOC, "Title", expectation)
            )
            .await,
            Err(invalid(MessageCodeWire::OnlineAddressNotAllowed))
        );
    }
    assert!(w.batches().is_empty());
    assert!(w.material_events().is_empty());
}

#[tokio::test]
async fn nobody_outside_the_topic_triggers_a_fetch() {
    let w = World::new().await;
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    for who in [human(OUTSIDER)] {
        assert_eq!(
            w.preview(who.clone(), "fake-docs", DOC).await,
            Err(WorkbenchError::NotFound)
        );
        assert_eq!(
            w.register(
                who,
                w.request(
                    w.command(),
                    DOC,
                    "Title",
                    expectation(&sha256_hex(STORED_BODY))
                )
            )
            .await,
            Err(WorkbenchError::NotFound)
        );
    }
    // A missing topic is the same `not found`.
    assert_eq!(
        preview_online_material(
            &w.ports(),
            &human(OWNER),
            OnlineMaterialPreviewRequestWire {
                topic_id: id(777),
                connection: "fake-docs".into(),
                address: DOC.into(),
            }
        )
        .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        w.register(
            human(OWNER),
            OnlineMaterialRegisterWire {
                topic_id: id(777),
                ..w.request(
                    w.command(),
                    DOC,
                    "Title",
                    expectation(&sha256_hex(STORED_BODY))
                )
            }
        )
        .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.fetches(), 0);
    assert!(w.batches().is_empty());
    // A non-person is refused before any port call.
    let calls = w.port_calls();
    let service = Principal {
        actor: Actor {
            kind: ActorKind::Agent,
            id: id(OWNER).to_string(),
        },
    };
    assert_eq!(
        w.preview(service.clone(), "fake-docs", DOC).await,
        Err(invalid(MessageCodeWire::PersonRequired))
    );
    assert_eq!(
        w.register(
            service,
            w.request(w.command(), DOC, "Title", expectation(&sha256_hex("x")))
        )
        .await,
        Err(invalid(MessageCodeWire::PersonRequired))
    );
    assert_eq!(w.port_calls(), calls);
    assert_eq!(w.fetches(), 0);
}

#[tokio::test]
async fn invalid_inputs_make_no_port_call() {
    let w = World::new().await;
    let good = expectation(&sha256_hex(STORED_BODY));
    let cases: Vec<(OnlineMaterialRegisterWire, MessageCodeWire)> = vec![
        (
            w.request(w.command(), DOC, "", good.clone()),
            MessageCodeWire::Required {
                field: RefusalFieldWire::MaterialTitle,
            },
        ),
        (
            w.request(w.command(), DOC, "   ", good.clone()),
            MessageCodeWire::Required {
                field: RefusalFieldWire::MaterialTitle,
            },
        ),
        (
            w.request(w.command(), DOC, "T\u{7}", good.clone()),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::MaterialTitle,
            },
        ),
        (
            w.request(w.command(), DOC, " T\n", good.clone()),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::MaterialTitle,
            },
        ),
        (
            w.request(w.command(), DOC, &"t".repeat(201), good.clone()),
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::MaterialTitle,
                limit: 200,
            },
        ),
        (
            w.request(w.command(), DOC, "T", expectation("")),
            MessageCodeWire::OnlinePreviewFirst,
        ),
        (
            w.request(w.command(), DOC, "T", expectation("ABC")),
            MessageCodeWire::OnlinePreviewFirst,
        ),
        (
            w.request(
                w.command(),
                DOC,
                "T",
                expectation(&sha256_hex("x").to_uppercase()),
            ),
            MessageCodeWire::OnlinePreviewFirst,
        ),
        (
            w.request(
                w.command(),
                DOC,
                "T",
                expectation(&format!("{}0", sha256_hex("x"))),
            ),
            MessageCodeWire::OnlinePreviewFirst,
        ),
    ];
    for (request, sentence) in cases {
        assert_eq!(
            w.register(human(OWNER), request).await,
            Err(invalid(sentence)),
            "{sentence:?}"
        );
    }
    assert_eq!(w.port_calls(), 0, "input refusals make no port call");
    // The exact title limit passes validation (and reaches the fetch).
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    w.register(
        human(OWNER),
        w.request(w.command(), DOC, &"t".repeat(200), good),
    )
    .await
    .unwrap();
    assert_eq!(w.fetches(), 1);
}

#[tokio::test]
async fn registering_records_one_event_five_contents_and_one_receipt() {
    let w = World::new().await;
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let command = w.command();
    let request = w.request(
        command,
        &format!("  {DOC}#section "),
        "  Tracer doc  ",
        expectation(&sha256_hex(STORED_BODY)),
    );
    let events = w.store.event_count();
    let receipt = w.register(human(OWNER), request.clone()).await.unwrap();
    assert!(!receipt.cursor.is_empty());
    // Exactly one event and one atomic batch.
    assert_eq!(w.store.event_count(), events + 1);
    let batches = w.batches();
    assert_eq!(batches.len(), 1);
    let batch = &batches[0];
    assert_eq!(batch.events.len(), 1);
    assert_eq!(batch.content_writes.len(), 5);
    assert!(batch.attachment_writes.is_empty());
    assert!(batch.topic_guard.is_none());
    assert_eq!(
        batch.expected_versions,
        [
            ExpectedStreamVersion {
                stream_id: w.topic,
                version: w
                    .store
                    .workbench_snapshot(w.topic)
                    .await
                    .unwrap()
                    .unwrap()
                    .access
                    .facts
                    .version
            },
            ExpectedStreamVersion {
                stream_id: ideapot_application::connector_scope_stream_id(w.topic),
                version: 2
            },
            ExpectedStreamVersion {
                stream_id: receipt.material_id,
                version: 0
            }
        ]
    );
    let event = &w.material_events()[0];
    assert_eq!(event.material_id, receipt.material_id);
    assert_eq!(event.topic_id, w.topic);
    assert_eq!(event.registered_by, id(OWNER));
    assert_eq!(event.audience, MaterialAudience::Registrant);
    assert!(event.attachment.is_none() && event.offline.is_none());
    assert_eq!(event.authored_at_micros, None);
    // Stored text and references, read back from the content store.
    let text = |reference: &ContentRef| w.store.content(reference).unwrap();
    assert_eq!(text(&event.title), "Tracer doc");
    assert_eq!(text(&event.body), STORED_BODY);
    assert_eq!(text(event.original_location.as_ref().unwrap()), DOC);
    assert_eq!(text(event.source_revision.as_ref().unwrap()), ETAG);
    let connector = event.connector.as_ref().unwrap();
    assert_eq!(text(&connector.provider), "Fake team docs");
    assert_eq!(connector.kind, ConnectorKind::Web);
    assert_eq!(connector.connection, "fake-docs");
    assert_eq!(connector.boundary, SourceBoundary::ConnectionInternal);
    assert_eq!(connector.collected_at_micros, NOW_MS * 1000);
    assert_eq!(connector.version, Some(ConnectorVersion::ETag));
    assert_eq!(connector.format, Some(OnlineFormat::Markdown));
    assert_eq!(connector.issue, None);
    // The digest is the SHA-256 of the stored text, computed independently.
    assert_eq!(
        connector.body_sha256.map(|digest| digest.to_string()),
        Some(sha256_hex(STORED_BODY))
    );
    // The stored event is canonical and carries the connector key.
    let stored = serde_json::to_string(event).unwrap();
    assert!(stored.contains("\"connector\""));
    assert_eq!(
        w.store.events().last().unwrap().header.payload,
        canonicalize(&DomainEvent::MaterialRegistered(event.clone()))
    );
    // The registrant's S-05.
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    let material = view
        .materials
        .iter()
        .find(|material| material.material_id == receipt.material_id)
        .unwrap();
    assert_eq!(material.channel, "Online material");
    assert_eq!(material.audience, "Only me");
    assert_eq!(material.title, "Tracer doc");
    assert_eq!(material.original_location, DOC);
    assert_eq!(material.source_revision, ETAG);
    assert!(material.can_share && !material.can_revise && !material.unconfirmed);
    assert!(!material.excluded);
    let online = material.online.as_ref().unwrap();
    assert_eq!(online.source, "Fake team docs");
    assert_eq!(online.boundary, "Connection-internal document");
    assert_eq!(online.collected_at_micros, NOW_MS * 1000);
    assert_eq!(online.version_kind.as_deref(), Some("ETag"));
    assert_eq!(
        online.sha256.as_deref(),
        Some(sha256_hex(STORED_BODY).as_str())
    );
    assert_eq!(online.issue, None);
    let detail = w
        .workbench()
        .material(id(OWNER), w.topic, receipt.material_id, None)
        .await
        .unwrap();
    assert_eq!(detail.body, STORED_BODY);
    assert!(detail.material.online.is_some());
    // No other member sees the material: not its title, address, body or
    // existence; and S-05 carries no member id.
    let other = w.workbench().read(id(OBSERVER), w.topic).await.unwrap();
    assert!(other.materials.is_empty());
    let other_json = serde_json::to_string(&other).unwrap();
    for secret in [
        "Tracer doc",
        "connector-fake",
        "Tracer",
        "Second line",
        "Fake team docs",
    ] {
        assert!(!other_json.contains(secret), "{secret}");
    }
    assert!(!other_json.contains(&receipt.material_id.to_string()));
    assert_eq!(
        w.workbench()
            .material(id(OBSERVER), w.topic, receipt.material_id, None)
            .await,
        Err(WorkbenchError::NotFound)
    );
    // The receipt itself carries only the registrant's own material id.
    let receipt_json = serde_json::to_string(&receipt).unwrap();
    assert!(!receipt_json.contains(&id(OWNER).to_string()));
    assert!(!contains_uuid(
        &receipt_json.replace(&receipt.material_id.to_string(), "")
    ));
}

#[tokio::test]
async fn an_etag_less_document_is_versioned_by_its_content_digest() {
    let w = World::new().await;
    w.stub.script(PLAIN, fetched(PLAIN, b"plain text\n", None));
    let receipt = w
        .register(
            human(OWNER),
            w.request(
                w.command(),
                PLAIN,
                "Plain",
                expectation(&sha256_hex("plain text\n")),
            ),
        )
        .await
        .unwrap();
    let event = &w.material_events()[0];
    assert_eq!(event.material_id, receipt.material_id);
    let connector = event.connector.as_ref().unwrap();
    assert_eq!(connector.version, Some(ConnectorVersion::ContentDigest));
    assert_eq!(
        w.store
            .content(event.source_revision.as_ref().unwrap())
            .unwrap(),
        format!("sha256:{}", sha256_hex("plain text\n"))
    );
    // A malformed ETag falls back to the digest too.
    w.stub.script(DOC, fetched(DOC, b"x\n", Some("caf\u{e9}")));
    w.register(
        human(OWNER),
        w.request(
            w.command(),
            DOC,
            "Odd etag",
            expectation(&sha256_hex("x\n")),
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        w.material_events()[1].connector.as_ref().unwrap().version,
        Some(ConnectorVersion::ContentDigest)
    );
}

#[tokio::test]
async fn a_replay_is_authorized_first_and_fetches_nothing() {
    let w = World::new().await;
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let request = w.request(
        w.command(),
        DOC,
        "Tracer doc",
        expectation(&sha256_hex(STORED_BODY)),
    );
    let first = w.register(human(OWNER), request.clone()).await.unwrap();
    assert_eq!(w.fetches(), 1);
    let again = w.register(human(OWNER), request.clone()).await.unwrap();
    assert_eq!(again, first);
    assert_eq!(w.fetches(), 1, "a replay does not fetch again");
    assert_eq!(w.batches().len(), 1);
    assert_eq!(w.material_events().len(), 1);
    // The same address spelled differently is the same request.
    let respelled = OnlineMaterialRegisterWire {
        address: format!(" {} ", DOC.replace("connector-fake", "CONNECTOR-FAKE")),
        ..request.clone()
    };
    assert_eq!(w.register(human(OWNER), respelled).await.unwrap(), first);
    // Another request under the same key conflicts.
    for changed in [
        OnlineMaterialRegisterWire {
            title: "Other title".into(),
            ..request.clone()
        },
        OnlineMaterialRegisterWire {
            address: PLAIN.into(),
            ..request.clone()
        },
        OnlineMaterialRegisterWire {
            expectation: OnlineExpectationWire::Unconfirmed,
            ..request.clone()
        },
        OnlineMaterialRegisterWire {
            expectation: expectation(&sha256_hex("other")),
            ..request.clone()
        },
        OnlineMaterialRegisterWire {
            connection: "fake-public".into(),
            ..request.clone()
        },
    ] {
        assert_eq!(
            w.register(human(OWNER), changed).await,
            Err(WorkbenchError::Conflict)
        );
    }
    assert_eq!(w.material_events().len(), 1);
    // A member removed since gets `not found`, never the receipt; a person
    // who was never a member cannot replay either.
    assert_eq!(
        w.register(human(OUTSIDER), request.clone()).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.fetches(), 1);
}

#[tokio::test]
async fn a_removed_registrant_cannot_replay_and_the_command_key_is_per_member() {
    let w = World::new().await;
    // The observer registers, then is removed.
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let request = w.request(
        w.command(),
        DOC,
        "Mina's doc",
        expectation(&sha256_hex(STORED_BODY)),
    );
    let receipt = w.register(human(OBSERVER), request.clone()).await.unwrap();
    assert_eq!(
        w.register(human(OBSERVER), request.clone()).await.unwrap(),
        receipt
    );
    w.membership(OBSERVER, MembershipAction::Remove).await;
    assert_eq!(
        w.register(human(OBSERVER), request.clone()).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.fetches(), 1);
    // The same command id from the owner is a different command.
    let owner = w.register(human(OWNER), request).await.unwrap();
    assert_ne!(owner.material_id, receipt.material_id);
}

#[tokio::test]
async fn a_changed_document_is_refused_and_writes_nothing() {
    let w = World::new().await;
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let previewed = match w.preview(human(OWNER), "fake-docs", DOC).await.unwrap() {
        OnlineMaterialPreviewWire::Fetched { sha256, .. } => sha256,
        other => panic!("{other:?}"),
    };
    // The document changes between preview and registration.
    w.stub
        .script(DOC, fetched(DOC, b"# Changed\n", Some("\"tracer-v2\"")));
    assert_eq!(
        w.register(
            human(OWNER),
            w.request(w.command(), DOC, "Tracer doc", expectation(&previewed))
        )
        .await,
        Err(invalid(MessageCodeWire::OnlineChanged))
    );
    // The source now fails.
    w.stub
        .script(DOC, WebFetchOutcome::Failed(ConnectorIssue::RateLimited));
    assert_eq!(
        w.register(
            human(OWNER),
            w.request(w.command(), DOC, "Tracer doc", expectation(&previewed))
        )
        .await,
        Err(invalid(MessageCodeWire::OnlineRefetchFailed {
            issue: ConnectorIssueWire::RateLimited
        }))
    );
    // A body that cannot be normalized counts as a failed fetch.
    w.stub.script(DOC, fetched(DOC, b"a\x00", None));
    assert_eq!(
        w.register(
            human(OWNER),
            w.request(w.command(), DOC, "Tracer doc", expectation(&previewed))
        )
        .await,
        Err(invalid(MessageCodeWire::OnlineRefetchFailed {
            issue: ConnectorIssueWire::UnsupportedFormat
        }))
    );
    assert_eq!(w.fetches(), 4);
    assert!(w.batches().is_empty());
    assert!(w.material_events().is_empty());
}

#[tokio::test]
async fn an_unconfirmed_registration_records_the_reason_at_registration_time() {
    let w = World::new().await;
    w.stub
        .script(DOC, WebFetchOutcome::Failed(ConnectorIssue::AccessDenied));
    let receipt = w
        .register(
            human(OWNER),
            w.request(
                w.command(),
                DOC,
                "Blocked doc",
                OnlineExpectationWire::Unconfirmed,
            ),
        )
        .await
        .unwrap();
    let batch = &w.batches()[0];
    assert_eq!(batch.events.len(), 1);
    assert_eq!(batch.content_writes.len(), 4);
    let event = &w.material_events()[0];
    assert_eq!(w.store.content(&event.body).as_deref(), Some(""));
    assert!(event.source_revision.is_none());
    assert_eq!(event.audience, MaterialAudience::Registrant);
    let connector = event.connector.as_ref().unwrap();
    assert_eq!(connector.issue, Some(ConnectorIssue::AccessDenied));
    assert!(connector.version.is_none() && connector.format.is_none());
    assert!(connector.body_sha256.is_none());
    assert!(event.is_unconfirmed());
    // S-05: unconfirmed with the reason, never offered as evidence.
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    let material = &view.materials[0];
    assert_eq!(material.material_id, receipt.material_id);
    assert!(material.unconfirmed && material.excluded);
    assert_eq!(material.channel, "Online material");
    let online = material.online.as_ref().unwrap();
    assert_eq!(online.issue.as_deref(), Some("The source denied access"));
    assert!(online.version_kind.is_none() && online.sha256.is_none());
    // It cannot be cited as evidence.
    let claim = handle_workbench(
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
            action: WorkbenchActionWire::RecordClaim {
                body: "Claim".into(),
                form: "Claim".into(),
                state: "Verified fact".into(),
                evidence: vec![ideapot_wire::workbench::MaterialCitationWire {
                    material_id: receipt.material_id,
                    version: 1,
                }],
                condition: None,
                review_result: Some("Checked".into()),
                scope: None,
                interprets: Vec::new(),
            },
        },
    )
    .await;
    assert_eq!(claim, Err(invalid(MessageCodeWire::EvidenceNotFetched)));
}

#[tokio::test]
async fn an_unconfirmed_registration_is_refused_once_the_document_is_available() {
    let w = World::new().await;
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    assert_eq!(
        w.register(
            human(OWNER),
            w.request(
                w.command(),
                DOC,
                "Recovered",
                OnlineExpectationWire::Unconfirmed
            )
        )
        .await,
        Err(invalid(MessageCodeWire::OnlineNowFetchable))
    );
    assert!(w.batches().is_empty());
    assert!(w.material_events().is_empty());
    assert_eq!(w.fetches(), 1);
}

#[tokio::test]
async fn the_topic_moving_during_the_fetch_conflicts_and_writes_nothing() {
    let w = World::new().await;
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let store = w.store.clone();
    let clock = w.clock.clone();
    let topic = w.topic;
    w.stub.on_fetch(Box::new(move || {
        let store = store.clone();
        let clock = clock.clone();
        Box::pin(async move {
            // The registrant's own membership ends while the fetch is in flight.
            handle_membership(
                store.as_ref(),
                store.clone(),
                &FakeId::new(5_000_000, 5_000),
                clock.as_ref(),
                &human(OWNER),
                MembershipRequest {
                    command_id: id(0xBEEF),
                    topic_id: topic,
                    member_id: id(OBSERVER),
                    action: MembershipAction::Remove,
                },
            )
            .await
            .expect("remove");
        })
    }));
    let before = w.store.event_count();
    let result = w
        .register(
            human(OBSERVER),
            w.request(
                w.command(),
                DOC,
                "Late",
                expectation(&sha256_hex(STORED_BODY)),
            ),
        )
        .await;
    assert_eq!(result, Err(WorkbenchError::Conflict));
    assert_eq!(
        w.store.event_count(),
        before + 1,
        "only the removal was written"
    );
    assert!(w.material_events().is_empty());
}

#[tokio::test]
async fn online_material_is_never_revised() {
    let w = World::new().await;
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let receipt = w
        .register(
            human(OWNER),
            w.request(
                w.command(),
                DOC,
                "Tracer doc",
                expectation(&sha256_hex(STORED_BODY)),
            ),
        )
        .await
        .unwrap();
    let revised = handle_workbench(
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
            action: WorkbenchActionWire::ReviseMaterial {
                material_id: receipt.material_id,
                version: 1,
                filename: "doc.md".into(),
                body: "# New\n".into(),
                reason: "Edited by hand".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        },
    )
    .await;
    assert_eq!(
        revised,
        Err(invalid(MessageCodeWire::OnlineChangesThroughSource))
    );
}

/// An event stored directly, the way a defective writer or a bad migration
/// would leave it.
async fn store_event(w: &World, event: MaterialRegistered, texts: &[(&ContentRef, &str)]) {
    let material = event.material_id;
    let event = DomainEvent::MaterialRegistered(event);
    w.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: material,
                version: 0,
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

fn reference(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

fn good_event(w: &World, material: u128) -> MaterialRegistered {
    MaterialRegistered {
        schema_version: 1,
        material_id: id(material),
        topic_id: w.topic,
        title: reference(material * 10 + 1),
        body: reference(material * 10 + 2),
        original_location: Some(reference(material * 10 + 3)),
        source_revision: Some(reference(material * 10 + 4)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(OWNER),
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Web,
            connection: "fake-docs".into(),
            provider: reference(material * 10 + 5),
            boundary: SourceBoundary::ConnectionInternal,
            collected_at_micros: 1_700_000_000_000_000,
            version: Some(ConnectorVersion::ETag),
            format: Some(OnlineFormat::Markdown),
            body_sha256: Some(ideapot_application::ContentDigest::of(b"text")),
            issue: None,
            revision: None,
            grant: Some(w.grant),
            git: None,
            conversation: None,
        }),
    }
}

async fn store_good(w: &World, event: &MaterialRegistered, material: u128) {
    let base = material * 10;
    store_event(
        w,
        event.clone(),
        &[
            (&reference(base + 1), "Stored title"),
            (&reference(base + 2), "text"),
            (&reference(base + 3), DOC),
            (&reference(base + 4), ETAG),
            (&reference(base + 5), "Fake team docs"),
        ],
    )
    .await;
}

/// One way a stored online source can be defective.
type Defect = Box<dyn Fn(&mut MaterialRegistered)>;

#[tokio::test]
async fn a_malformed_stored_source_makes_reads_and_commands_unavailable() {
    use ideapot_application::{MaterialAttachment, OfflineKind, OfflineRecord};
    // Each defect alone, stored directly, must stop the registrant's read.
    let defects: Vec<(&str, Defect)> = vec![
        (
            "members audience",
            Box::new(|e| e.audience = MaterialAudience::TopicMembers),
        ),
        ("no location", Box::new(|e| e.original_location = None)),
        (
            "authored time",
            Box::new(|e| e.authored_at_micros = Some(1)),
        ),
        (
            "with offline",
            Box::new(|e| {
                e.offline = Some(OfflineRecord {
                    kind: OfflineKind::Record,
                    participation_context: reference(900),
                })
            }),
        ),
        (
            "bad connection",
            Box::new(|e| e.connector.as_mut().unwrap().connection = "Bad Id".into()),
        ),
        (
            "no digest",
            Box::new(|e| e.connector.as_mut().unwrap().body_sha256 = None),
        ),
        (
            "no version",
            Box::new(|e| e.connector.as_mut().unwrap().version = None),
        ),
        (
            "no format",
            Box::new(|e| e.connector.as_mut().unwrap().format = None),
        ),
        ("no revision", Box::new(|e| e.source_revision = None)),
        (
            "issue with success fields",
            Box::new(|e| e.connector.as_mut().unwrap().issue = Some(ConnectorIssue::NotFound)),
        ),
        (
            "collected at zero",
            Box::new(|e| e.connector.as_mut().unwrap().collected_at_micros = 0),
        ),
        (
            "provider version zero",
            Box::new(|e| e.connector.as_mut().unwrap().provider.version = 0),
        ),
    ];
    for (name, defect) in defects {
        let w = World::new().await;
        let mut event = good_event(&w, 7);
        defect(&mut event);
        store_good(&w, &event, 7).await;
        assert_eq!(
            w.workbench().read(id(OWNER), w.topic).await.map(|_| ()),
            Err(WorkbenchError::Unavailable),
            "{name}"
        );
        assert_eq!(
            w.workbench()
                .material(id(OWNER), w.topic, id(7), None)
                .await
                .map(|_| ()),
            Err(WorkbenchError::Unavailable),
            "{name}"
        );
    }
    // With an attachment as well.
    let w = World::new().await;
    let mut event = good_event(&w, 7);
    event.attachment = Some(MaterialAttachment {
        channel: ideapot_application::InputChannel::Pdf,
        blob: ideapot_application::BlobRef::of(ideapot_application::BlobKey(id(50)), b"%PDF-1.4"),
        media_type: ideapot_application::PDF_MEDIA_TYPE.into(),
        extraction: ideapot_application::ExtractionState::Extracted,
        extraction_issue: None,
    });
    store_good(&w, &event, 7).await;
    assert_eq!(
        w.workbench().read(id(OWNER), w.topic).await.map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
    // The well-formed twin reads fine, and a command that touches a malformed
    // material is unavailable too.
    let w = World::new().await;
    let event = good_event(&w, 7);
    store_good(&w, &event, 7).await;
    assert_eq!(
        w.workbench()
            .read(id(OWNER), w.topic)
            .await
            .unwrap()
            .materials
            .len(),
        1
    );
    let mut broken = good_event(&w, 8);
    broken.connector.as_mut().unwrap().body_sha256 = None;
    store_good(&w, &broken, 8).await;
    assert_eq!(
        w.workbench().read(id(OWNER), w.topic).await.map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
    let withdraw = handle_workbench(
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
                material_id: id(8),
                reason: "Wrong".into(),
            },
        },
    )
    .await;
    assert_eq!(withdraw, Err(WorkbenchError::Unavailable));
    // So are citing it as evidence and revising it.
    let run = |action: WorkbenchActionWire| {
        let w = &w;
        async move {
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
                    action,
                },
            )
            .await
        }
    };
    assert_eq!(
        run(WorkbenchActionWire::RecordClaim {
            body: "Claim".into(),
            form: "Claim".into(),
            state: "Verified fact".into(),
            evidence: vec![ideapot_wire::workbench::MaterialCitationWire {
                material_id: id(8),
                version: 1,
            }],
            condition: None,
            scope: None,
            review_result: Some("Checked".into()),
            interprets: Vec::new(),
        })
        .await,
        Err(WorkbenchError::Unavailable)
    );
    assert_eq!(
        run(WorkbenchActionWire::ReviseMaterial {
            material_id: id(8),
            version: 1,
            filename: "doc.md".into(),
            body: "# New\n".into(),
            reason: "Edited".into(),
            attachment: None,
            interpretation: None,
            position: None,
        })
        .await,
        Err(WorkbenchError::Unavailable)
    );
}

/// A registered PDF material with its attachment metadata and bytes stored,
/// carrying an online source when `online` (a defect: the two never coexist).
async fn store_pdf(w: &World, blobs: &MemoryBlobStore, online: bool) -> Uuid {
    use ideapot_application::BlobStorePort;
    use ideapot_application::{
        AttachmentReservation, AttachmentWrite, BlobKey, ContentStorePort, ExtractionState,
        InputChannel, MaterialAttachment, ReservationState, PDF_MEDIA_TYPE,
    };
    let material = id(if online { 70 } else { 71 });
    let key = BlobKey(id(if online { 700 } else { 710 }));
    let blob = blobs.put(key, b"%PDF-1.4\n%%EOF\n".to_vec()).await.unwrap();
    let attachment = MaterialAttachment {
        channel: InputChannel::Pdf,
        blob,
        media_type: PDF_MEDIA_TYPE.into(),
        extraction: ExtractionState::Extracted,
        extraction_issue: None,
    };
    w.store
        .reserve_attachment(&AttachmentReservation {
            key,
            principal_id: id(OWNER),
            topic_id: w.topic,
            state: ReservationState::Reserved,
            reserved_at_micros: 1,
            expires_at_micros: i64::MAX / 2,
            target_material_id: None,
        })
        .await
        .unwrap();
    let mut event = good_event(w, if online { 70 } else { 71 });
    event.attachment = Some(attachment.clone());
    event.audience = MaterialAudience::TopicMembers;
    event.original_location = None;
    event.source_revision = None;
    if !online {
        event.connector = None;
    } else {
        event.original_location = Some(reference(703));
    }
    let batch_event = DomainEvent::MaterialRegistered(event.clone());
    w.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: material,
                version: 0,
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
                    payload: canonicalize(&batch_event),
                },
                event: batch_event,
            }],
            content_writes: [event.title.clone(), event.body.clone()]
                .into_iter()
                .chain(event.connector.iter().map(|c| c.provider.clone()))
                .chain(event.original_location.clone())
                .map(|reference| ContentWrite {
                    reference,
                    body: "stored".into(),
                })
                .collect(),
            attachment_writes: vec![AttachmentWrite {
                material_id: material,
                version: 1,
                topic_id: w.topic,
                attachment,
            }],
            reservation_judged_at_micros: Some(2),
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
        .expect("pdf fixture");
    material
}

#[tokio::test]
async fn a_malformed_online_source_serves_no_original() {
    let w = World::new().await;
    let blobs = MemoryBlobStore::new();
    // Control: the same PDF without an online source serves its bytes.
    let plain = store_pdf(&w, &blobs, false).await;
    let (_, _, bytes) = w
        .workbench()
        .original(&blobs, id(OWNER), w.topic, plain, None)
        .await
        .expect("a well-formed PDF original is served");
    assert_eq!(bytes, b"%PDF-1.4\n%%EOF\n");
    // An online source beside an attachment is malformed: nothing is served.
    let broken = store_pdf(&w, &blobs, true).await;
    assert_eq!(
        w.workbench()
            .original(&blobs, id(OWNER), w.topic, broken, None)
            .await
            .map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
}

#[tokio::test]
async fn a_rolled_back_commit_leaves_no_event_content_or_receipt() {
    use ideapot_application::testkit::conformance::persistence::CommitStage;
    let w = World::new().await;
    w.stub.script(DOC, fetched(DOC, RAW_BODY, Some(ETAG)));
    let request = w.request(
        w.command(),
        DOC,
        "Tracer doc",
        expectation(&sha256_hex(STORED_BODY)),
    );
    let before = w.store.event_count();
    w.store.fail_next_commit_at(CommitStage::TransactionCommit);
    assert!(w.register(human(OWNER), request.clone()).await.is_err());
    assert_eq!(w.store.event_count(), before);
    // The retry is a first execution and records exactly one material.
    let receipt = w.register(human(OWNER), request).await.unwrap();
    assert_eq!(w.material_events().len(), 1);
    assert_eq!(w.material_events()[0].material_id, receipt.material_id);
}
