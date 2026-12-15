// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Connector scope enforcement (11.4): preview, register and import again are
//! judged by the connection's configuration intersected with the topic's
//! active grants, before any request; the material records the grant that
//! permitted it; a revoked grant leaves the material and its citations as
//! they are but closes new use; a grant or revocation that lands while a
//! fetch is in flight is a `Conflict` (register) or a refusal without a body
//! (preview); a corrupt stored scope is `Unavailable`.

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::ports::realtime::{EventScope, ReplayBatch};
use ideapot_application::{
    canonicalize,
    connectors_config::{check_address, ConnectorsConfig},
    grant_connector_scope, handle_membership, handle_open_topic, handle_workbench,
    import_online_material_again, online_sources, preview_online_material,
    register_online_material, revoke_connector_scope,
    services::sharing_policy::{designate_sharing_admin, SharingPolicyCommandPorts},
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        connector_stub::{open_admission, seed_connector_scope, StubConnectorFetch},
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    Actor, ActorKind, CommitBatch, CommitPort, ConnectorAdmission, ConnectorKind, ConnectorPorts,
    ConnectorScopeCommandPorts, ConnectorScopeEvent, ConnectorScopeGranted, ConnectorScopeRequest,
    ConnectorScopeRevoked, ConnectorScopeState, ConnectorSource, ConnectorVersion, ContentDigest,
    ContentRef, ContentWrite, DomainEvent, EventHeader, ExpectedStreamVersion, FetchedBody, IdPort,
    IdempotencyKey, IdempotencyRecord, LedgerReaderPort, MaterialAudience, MaterialRegistered,
    MaterialRevised, MembershipAction, MembershipRequest, OnlineFormat, OpenTopicRequest,
    PermittedWebScopes, Principal, RecordedDomainEvent, ScopeTarget, SourceBoundary,
    TopicWorkbenchService, Uuid, WebFetchOutcome, WebScope, WorkbenchError,
};
use ideapot_application::{PortError, WorkbenchReadPort, WorkbenchSnapshot};
use ideapot_kernel::LedgerPosition;
use ideapot_wire::{
    connector::{
        ImportOnlineMaterialAgainRequestWire, ImportOnlineMaterialAgainWire,
        ImportOnlineOutcomeWire, OnlineExpectationWire, OnlineMaterialPreviewRequestWire,
        OnlineMaterialPreviewWire, OnlineMaterialReceiptWire, OnlineMaterialRegisterWire,
    },
    workbench::{MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire},
};

const OWNER: u128 = 1;
const MEMBER: u128 = 2;
const NOW_MS: i64 = 1_700_000_000_000;

const ORIGIN: &str = "http://connector-fake:8090";
const PUBLIC_ORIGIN: &str = "http://public-web.connector-fake.test:8090";

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "auth": {"scheme": "none"}, "origins": ["http://connector-fake:8090"] },
  { "id": "fake-public", "kind": "web", "label": "Fake public web", "boundary": "public_web",
    "network": "public", "auth": {"scheme": "none"}, "origins": ["http://public-web.connector-fake.test:8090"] } ] }"#;

const SCOPED: &str = "http://connector-fake:8090/docs/scoped/a.md";
const OTHER: &str = "http://connector-fake:8090/docs/other.md";
const MISSING: &str = "http://connector-fake:8090/docs/missing.md";
const PUBLIC_DOC: &str = "http://public-web.connector-fake.test:8090/docs/page.md";
const BODY: &[u8] = b"# Scoped\nA line\n";
const STORED: &str = "# Scoped\nA line\n";

// The fixed sentences, written out here independently of the service.
const NOT_ALLOWED: &str = "This address is not among the allowed online sources.";
const IMPORT_REVOKED: &str = "The connector scope for this material was revoked.";
const CITE_REVOKED: &str = "Material whose connector scope was revoked cannot be cited as evidence";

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

fn refused() -> WorkbenchError {
    WorkbenchError::Invalid(NOT_ALLOWED.into())
}

fn page(address: &str) -> WebFetchOutcome {
    WebFetchOutcome::Fetched(FetchedBody {
        final_address: address.into(),
        format: OnlineFormat::Markdown,
        bytes: BODY.to_vec(),
        etag: Some("\"v1\"".into()),
    })
}

fn fetched_expectation() -> OnlineExpectationWire {
    OnlineExpectationWire::Fetched {
        sha256: ContentDigest::of(STORED.as_bytes()).to_string(),
    }
}

/// Topic `topic` (owner and one member) and a second topic `other` of the
/// owner, who is also a sharing administrator.
struct World {
    store: Arc<MemoryCommitPort>,
    stub: Arc<StubConnectorFetch>,
    config: ConnectorsConfig,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    other: Uuid,
    next_command: AtomicUsize,
    admission: ConnectorAdmission,
}

impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        store.set_handle(id(OWNER), "owner");
        store.set_handle(id(MEMBER), "mina");
        let ids = FakeId::new(1_000_000, 1_000);
        let clock = Arc::new(FakeClock::new(NOW_MS));
        let mut topics = Vec::new();
        for n in 0..2u128 {
            topics.push(
                handle_open_topic(
                    store.as_ref(),
                    &ids,
                    clock.as_ref(),
                    &human(OWNER),
                    OpenTopicRequest {
                        command_id: id(0xC0DE_0000 + n),
                        title: format!("Topic {n}"),
                        purpose: "Scoped fetching".into(),
                    },
                )
                .await
                .expect("open topic")
                .topic_id,
            );
        }
        let config = ConnectorsConfig::parse(CONFIG).expect("config");
        let world = Self {
            stub: Arc::new(StubConnectorFetch::new(config.clone())),
            config,
            store,
            ids,
            clock,
            topic: topics[0],
            other: topics[1],
            next_command: AtomicUsize::new(100),
            admission: open_admission(),
        };
        handle_membership(
            world.store.as_ref(),
            world.store.clone(),
            &world.ids,
            world.clock.as_ref(),
            &human(OWNER),
            MembershipRequest {
                command_id: world.command(),
                topic_id: world.topic,
                member_id: id(MEMBER),
                action: MembershipAction::Admit,
            },
        )
        .await
        .expect("membership");
        designate_sharing_admin(
            SharingPolicyCommandPorts {
                commit: world.store.as_ref(),
                ledger: world.store.as_ref(),
                ids: &world.ids,
                clock: world.clock.as_ref(),
            },
            &human(OWNER),
            id(OWNER),
            true,
            world.command(),
        )
        .await
        .expect("designation");
        world.stub.script(SCOPED, page(SCOPED));
        world.stub.script(OTHER, page(OTHER));
        world.stub.script(PUBLIC_DOC, page(PUBLIC_DOC));
        world
    }

    fn command(&self) -> Uuid {
        id(0xC0DE_1000 + self.next_command.fetch_add(1, Ordering::SeqCst) as u128)
    }

    fn ports(&self) -> ConnectorPorts<'_> {
        ConnectorPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            access: self.store.as_ref(),
            fetch: self.stub.as_ref(),
            ids: &self.ids,
            content: self.store.as_ref(),
            ledger: self.store.as_ref(),
            admission: &self.admission,
            clock: self.clock.as_ref(),
        }
    }

    fn scope_request(
        &self,
        topic: Uuid,
        connection: &str,
        origin: &str,
        prefix: &str,
    ) -> ConnectorScopeRequest {
        ConnectorScopeRequest {
            topic_id: topic,
            command_id: self.command(),
            connection: connection.into(),
            target: ScopeTarget::Origin(origin.into()),
            path_prefix: Some(prefix.into()),
        }
    }

    fn scope_ports(&self) -> ConnectorScopeCommandPorts<'_> {
        ConnectorScopeCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ledger: self.store.as_ref(),
            content: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    /// The administrator allows `prefix` of `origin` for `topic`; returns the
    /// id of the grant that is active for exactly that scope.
    async fn grant(&self, topic: Uuid, connection: &str, origin: &str, prefix: &str) -> Uuid {
        grant_connector_scope(
            &self.scope_ports(),
            &self.config,
            &human(OWNER),
            self.scope_request(topic, connection, origin, prefix),
        )
        .await
        .expect("grant");
        self.active_grant(topic, connection, origin, prefix).await
    }

    async fn revoke(&self, topic: Uuid, connection: &str, origin: &str, prefix: &str) {
        revoke_connector_scope(
            &self.scope_ports(),
            &self.config,
            &human(OWNER),
            self.scope_request(topic, connection, origin, prefix),
        )
        .await
        .expect("revoke");
    }

    async fn active_grant(
        &self,
        topic: Uuid,
        connection: &str,
        origin: &str,
        prefix: &str,
    ) -> Uuid {
        let mut state = ConnectorScopeState::new(topic);
        for recorded in self
            .store
            .load_events(ideapot_application::connector_scope_stream_id(topic))
            .await
            .unwrap()
        {
            state.apply_domain(&recorded.event).expect("scope stream");
        }
        let digest = WebScope::new(origin, Some(prefix)).unwrap().digest();
        state
            .active_with(connection, &digest)
            .expect("an active grant")
            .grant_id
    }

    fn events(&self) -> usize {
        self.store.event_count()
    }

    fn fetches(&self) -> usize {
        self.stub.calls().len()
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

    async fn register(
        &self,
        who: u128,
        connection: &str,
        address: &str,
        expectation: OnlineExpectationWire,
    ) -> Result<OnlineMaterialReceiptWire, WorkbenchError> {
        register_online_material(
            &self.ports(),
            &human(who),
            OnlineMaterialRegisterWire {
                topic_id: self.topic,
                command_id: self.command(),
                connection: connection.into(),
                address: address.into(),
                title: "Scoped doc".into(),
                expectation,
            },
        )
        .await
    }

    async fn import(
        &self,
        who: u128,
        material: Uuid,
        version: u64,
    ) -> Result<ImportOnlineMaterialAgainWire, WorkbenchError> {
        import_online_material_again(
            &self.ports(),
            &human(who),
            ImportOnlineMaterialAgainRequestWire {
                topic_id: self.topic,
                command_id: self.command(),
                material_id: material,
                expected_version: version,
            },
        )
        .await
    }

    async fn cite(&self, material: Uuid, version: u64) -> Result<(), WorkbenchError> {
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
            &human(OWNER),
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

    fn workbench(&self) -> TopicWorkbenchService {
        TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    /// The registrant's S-05 row of `material`: `(excluded, scope_revoked,
    /// can_import_again, version)`.
    async fn row(&self, material: Uuid) -> (bool, bool, bool, u64) {
        let view = self.workbench().read(id(OWNER), self.topic).await.unwrap();
        let row = view
            .materials
            .iter()
            .find(|row| row.material_id == material)
            .expect("the registrant sees the material");
        let online = row.online.as_ref().expect("an online material");
        (
            row.excluded,
            online.scope_revoked,
            online.can_import_again,
            row.version,
        )
    }

    fn registered(&self) -> Vec<MaterialRegistered> {
        self.store
            .events()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::MaterialRegistered(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    fn revised(&self) -> Vec<MaterialRevised> {
        self.store
            .events()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::MaterialRevised(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    /// A scope event written behind the service's back, its body not what its
    /// digest says.
    async fn plant_corrupt_scope(&self) {
        let reference = ContentRef {
            content_id: id(0xBAD0_0001),
            version: 1,
        };
        let stream = ideapot_application::connector_scope_stream_id(self.topic);
        let event = DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(
            ConnectorScopeGranted {
                topic_id: self.topic,
                grant_id: id(0xBAD1_0001),
                connection: "fake-docs".into(),
                kind: ConnectorKind::Web,
                scope: reference.clone(),
                scope_sha256: ContentDigest::of(b"web-scope-v1\nhttp://connector-fake:8090\n/"),
                granted_by: id(OWNER),
            },
        ));
        let version = self.store.load_events(stream).await.unwrap().len() as u64;
        self.store
            .commit(CommitBatch {
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version,
                }],
                topic_guard: None,
                events: vec![RecordedDomainEvent {
                    header: EventHeader {
                        schema_version: 1,
                        event_id: self.ids.next_event_id(),
                        causation_id: id(0xBAD2_0001),
                        correlation_id: id(0xBAD2_0001),
                        actor: human(OWNER).actor,
                        recorded_at: 1,
                        stream_id: stream,
                        payload: canonicalize(&event),
                    },
                    event,
                }],
                content_writes: vec![ContentWrite {
                    reference,
                    body: "not the scope the digest names".into(),
                }],
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "Plant".into(),
                        scope_marker: "fixture".into(),
                        key: id(0xBAD2_0001),
                    },
                    request_digest: [0; 32],
                    result_bytes: Vec::new(),
                },
            })
            .await
            .expect("plant");
    }

    /// The revocation of a grant that was never made, written behind the
    /// service's back: no honest writer produces it.
    async fn plant_unknown_revocation(&self) {
        let stream = ideapot_application::connector_scope_stream_id(self.topic);
        let event = DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
            ConnectorScopeRevoked {
                topic_id: self.topic,
                grant_id: id(0xBAD1_0002),
                revoked_by: id(OWNER),
            },
        ));
        let version = self.store.load_events(stream).await.unwrap().len() as u64;
        self.store
            .commit(CommitBatch {
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version,
                }],
                topic_guard: None,
                events: vec![RecordedDomainEvent {
                    header: EventHeader {
                        schema_version: 1,
                        event_id: self.ids.next_event_id(),
                        causation_id: id(0xBAD2_0002),
                        correlation_id: id(0xBAD2_0002),
                        actor: human(OWNER).actor,
                        recorded_at: 1,
                        stream_id: stream,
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
                        command_type: "Plant".into(),
                        scope_marker: "revocation".into(),
                        key: id(0xBAD2_0002),
                    },
                    request_digest: [0; 32],
                    result_bytes: Vec::new(),
                },
            })
            .await
            .expect("plant revocation");
    }

    /// An online material of the owner stored the way registration leaves it,
    /// with the given grant (`None`: recorded before scopes existed).
    async fn plant_material(&self, n: u128, grant: Option<Uuid>) -> Uuid {
        let material = id(0x9A00_0000 + n);
        let reference = |k: u128| ContentRef {
            content_id: id(0x9A00_0000 + n * 16 + k),
            version: 1,
        };
        let event = DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: self.topic,
            title: reference(1),
            body: reference(2),
            original_location: Some(reference(3)),
            source_revision: Some(reference(4)),
            authored_at_micros: None,
            audience: MaterialAudience::Registrant,
            registered_by: id(OWNER),
            attachment: None,
            offline: None,
            connector: Some(ConnectorSource {
                kind: ConnectorKind::Web,
                connection: "fake-docs".into(),
                provider: reference(5),
                boundary: SourceBoundary::ConnectionInternal,
                collected_at_micros: 1_700_000_000_000_000,
                version: Some(ConnectorVersion::ETag),
                format: Some(OnlineFormat::Markdown),
                body_sha256: Some(ContentDigest::of(STORED.as_bytes())),
                issue: None,
                revision: None,
                grant,
                git: None,
                conversation: None,
            }),
        });
        let texts = [
            (reference(1), "Planted"),
            (reference(2), STORED),
            (reference(3), SCOPED),
            (reference(4), "\"v1\""),
            (reference(5), "Fake team docs"),
        ];
        self.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: material,
                    version: 0,
                }],
                events: vec![RecordedDomainEvent {
                    header: EventHeader {
                        schema_version: 1,
                        event_id: self.ids.next_event_id(),
                        causation_id: id(0xDEAD),
                        correlation_id: id(0xDEAD),
                        actor: human(OWNER).actor,
                        recorded_at: 1,
                        stream_id: material,
                        payload: canonicalize(&event),
                    },
                    event,
                }],
                content_writes: texts
                    .into_iter()
                    .map(|(reference, body)| ContentWrite {
                        reference,
                        body: body.into(),
                    })
                    .collect(),
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "Plant".into(),
                        scope_marker: "material".into(),
                        key: self.ids.next_uuid(),
                    },
                    request_digest: [0; 32],
                    result_bytes: Vec::new(),
                },
            })
            .await
            .expect("plant material");
        material
    }

    /// Every later fetch first runs `act` (the world changes while the
    /// request is in flight).
    fn during_fetch<F, Fut>(&self, act: F)
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        self.stub.on_fetch(Box::new(move || {
            Box::pin(act()) as Pin<Box<dyn Future<Output = ()> + Send>>
        }));
    }
}

#[tokio::test]
async fn an_address_inside_a_grant_is_fetched_and_the_longest_prefix_is_recorded() {
    let w = World::new().await;
    let wide = w.grant(w.topic, "fake-docs", ORIGIN, "/docs/").await;
    let narrow = w.grant(w.topic, "fake-docs", ORIGIN, "/docs/scoped/").await;
    assert_ne!(wide, narrow);

    // Both members of the topic may preview; the preview shows the document.
    for who in [OWNER, MEMBER] {
        let preview = w.preview(who, "fake-docs", SCOPED).await.unwrap();
        assert!(matches!(preview, OnlineMaterialPreviewWire::Fetched { .. }));
    }
    assert_eq!(w.fetches(), 2);

    // The material carries the grant with the longest path prefix.
    let inside = w
        .register(OWNER, "fake-docs", SCOPED, fetched_expectation())
        .await
        .unwrap();
    let outside_narrow = w
        .register(OWNER, "fake-docs", OTHER, fetched_expectation())
        .await
        .unwrap();
    let grants: Vec<(Uuid, Option<Uuid>)> = w
        .registered()
        .iter()
        .map(|event| (event.material_id, event.connector.as_ref().unwrap().grant))
        .collect();
    assert_eq!(
        grants,
        [
            (inside.material_id, Some(narrow)),
            (outside_narrow.material_id, Some(wide))
        ]
    );
    // An unconfirmed registration inside a grant records it too.
    let unconfirmed = w
        .register(
            OWNER,
            "fake-docs",
            "http://connector-fake:8090/docs/scoped/gone.md",
            OnlineExpectationWire::Unconfirmed,
        )
        .await
        .unwrap();
    let recorded = w.registered().pop().unwrap();
    assert_eq!(recorded.material_id, unconfirmed.material_id);
    assert_eq!(recorded.connector.unwrap().grant, Some(narrow));

    // Import again binds the revision to the grant that permits the address
    // now, and the registration commit declared the scope stream.
    w.stub.script(
        "http://connector-fake:8090/docs/scoped/gone.md",
        page("http://connector-fake:8090/docs/scoped/gone.md"),
    );
    let imported = w.import(OWNER, unconfirmed.material_id, 1).await.unwrap();
    assert_eq!(imported.outcome, ImportOnlineOutcomeWire::Imported);
    assert_eq!(
        w.revised()[0].connector.as_ref().unwrap().grant,
        Some(narrow)
    );
    assert_eq!(w.row(inside.material_id).await, (false, false, false, 1));
}

#[tokio::test]
async fn permitted_scopes_choose_the_longest_prefix_then_the_smallest_grant_id() {
    let config = ConnectorsConfig::parse(CONFIG).unwrap();
    let docs = config.web("fake-docs").unwrap();
    let at = |path: &str| check_address(docs, &format!("{ORIGIN}{path}")).unwrap();
    let scope = |prefix: &str| WebScope::new(ORIGIN, Some(prefix)).unwrap();
    let mut permitted = PermittedWebScopes::none();
    permitted.insert("fake-docs", id(9), scope("/docs/"));
    permitted.insert("fake-docs", id(5), scope("/docs/a/"));
    permitted.insert("fake-docs", id(3), scope("/docs/a/"));
    permitted.insert("fake-public", id(1), scope("/"));
    assert_eq!(
        permitted.permits("fake-docs", &at("/docs/a/x.md")),
        Some(id(3))
    );
    assert_eq!(
        permitted.permits("fake-docs", &at("/docs/b/x.md")),
        Some(id(9))
    );
    assert_eq!(permitted.permits("fake-docs", &at("/other.md")), None);
    // Another connection's grant never permits this one.
    assert_eq!(permitted.permits("fake-auth", &at("/docs/a/x.md")), None);
    // A grant of the same path on another origin does not permit this one.
    let mut elsewhere = PermittedWebScopes::none();
    elsewhere.insert(
        "fake-docs",
        id(1),
        WebScope::new("http://elsewhere.test:8090", Some("/")).unwrap(),
    );
    assert_eq!(elsewhere.permits("fake-docs", &at("/docs/a/x.md")), None);
    assert_eq!(
        PermittedWebScopes::none().permits("fake-docs", &at("/")),
        None
    );
}

#[tokio::test]
async fn every_address_outside_the_grants_is_the_same_refusal_with_no_request_and_no_write() {
    let w = World::new().await;
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/scoped/").await;
    // A grant of the same scope on another topic permits nothing here.
    w.grant(w.other, "fake-docs", ORIGIN, "/docs/only-other/")
        .await;
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/gone/").await;
    w.revoke(w.topic, "fake-docs", ORIGIN, "/docs/gone/").await;
    let cases = [
        // The same origin, a document that exists / does not exist.
        ("fake-docs", OTHER),
        ("fake-docs", MISSING),
        // A connection without any grant.
        ("fake-public", PUBLIC_DOC),
        // Granted on another topic only.
        (
            "fake-docs",
            "http://connector-fake:8090/docs/only-other/x.md",
        ),
        // Granted and revoked.
        ("fake-docs", "http://connector-fake:8090/docs/gone/x.md"),
        // Path tricks around the granted prefix.
        (
            "fake-docs",
            "http://connector-fake:8090/docs/scoped/%2E%2E/x",
        ),
        ("fake-docs", "http://connector-fake:8090/docs/scopedX/a.md"),
        ("fake-docs", "http://connector-fake:8090/docs/scoped"),
    ];
    let events = w.events();
    let mut seen = BTreeSet::new();
    for (connection, address) in cases {
        let preview = w.preview(OWNER, connection, address).await;
        let fetched = w
            .register(OWNER, connection, address, fetched_expectation())
            .await;
        let unconfirmed = w
            .register(
                OWNER,
                connection,
                address,
                OnlineExpectationWire::Unconfirmed,
            )
            .await;
        for outcome in [
            preview.map(|_| ()),
            fetched.map(|_| ()),
            unconfirmed.map(|_| ()),
        ] {
            assert_eq!(outcome, Err(refused()), "{connection} {address}");
            seen.insert(format!("{outcome:?}"));
        }
    }
    assert_eq!(seen.len(), 1, "one value, one text: {seen:?}");
    assert_eq!(w.fetches(), 0, "nothing was requested");
    assert_eq!(w.events(), events, "nothing was written");
    // The control: the one granted prefix still works.
    w.preview(OWNER, "fake-docs", SCOPED).await.unwrap();
    assert_eq!(w.fetches(), 1);
}

#[tokio::test]
async fn the_source_list_has_only_connections_with_an_active_grant_inside_their_origins() {
    let w = World::new().await;
    assert!(listed(&w).await.is_empty());
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/scoped/").await;
    w.grant(w.topic, "fake-docs", ORIGIN, "/").await;
    assert_eq!(
        listed(&w).await,
        [(
            "fake-docs".to_owned(),
            vec![
                "http://connector-fake:8090/docs/scoped/".to_owned(),
                "http://connector-fake:8090/".to_owned()
            ]
        )]
    );
    // A grant whose origin the connection's configuration does not allow
    // (the operator moved the connection since) lists nothing.
    seed_connector_scope(
        w.store.as_ref(),
        w.store.as_ref(),
        w.topic,
        "fake-public",
        "http://moved.public.test:8090",
        "/",
    )
    .await;
    assert_eq!(listed(&w).await.len(), 1);
    w.grant(w.topic, "fake-public", PUBLIC_ORIGIN, "/docs/")
        .await;
    assert_eq!(
        listed(&w)
            .await
            .into_iter()
            .map(|(connection, _)| connection)
            .collect::<Vec<_>>(),
        ["fake-docs", "fake-public"]
    );
    // A non-member reads nothing; a grant on another topic is not listed.
    w.grant(w.other, "fake-docs", ORIGIN, "/other-only/").await;
    assert_eq!(
        online_sources(&w.ports(), &human(99), w.topic).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(listed(&w).await[0].1.len(), 2);
}

#[tokio::test]
async fn a_revoked_scope_marks_the_material_and_closes_new_use_but_changes_nothing_else() {
    let w = World::new().await;
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/scoped/").await;
    let fetched = w
        .register(OWNER, "fake-docs", SCOPED, fetched_expectation())
        .await
        .unwrap()
        .material_id;
    let gone = "http://connector-fake:8090/docs/scoped/gone.md";
    let unconfirmed = w
        .register(OWNER, "fake-docs", gone, OnlineExpectationWire::Unconfirmed)
        .await
        .unwrap()
        .material_id;
    w.cite(fetched, 1).await.expect("cited while granted");
    assert_eq!(w.row(fetched).await, (false, false, false, 1));
    assert_eq!(w.row(unconfirmed).await, (true, false, true, 1));
    let claims_before = w.workbench().read(id(OWNER), w.topic).await.unwrap().claims;
    assert_eq!(claims_before.len(), 1);
    let cited = claims_before[0].evidence.clone();
    let fetches = w.fetches();

    // The revocation is the only new fact.
    let events = w.events();
    w.revoke(w.topic, "fake-docs", ORIGIN, "/docs/scoped/")
        .await;
    assert_eq!(w.events(), events + 1);

    // The material shows revoked and leaves every consumer of `excluded()`;
    // its versions and the claim's citation are untouched.
    assert_eq!(w.row(fetched).await, (true, true, false, 1));
    assert_eq!(w.row(unconfirmed).await, (true, true, false, 1));
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    assert_eq!(view.claims.len(), 1);
    assert_eq!(view.claims[0].evidence, cited);
    assert_eq!(view.claims[0].version, claims_before[0].version);
    assert_eq!(cited[0].material_id, fetched);
    let (registered, revised) = (w.registered().len(), w.revised().len());
    assert_eq!((registered, revised), (2, 0));

    // A new citation is refused with its own sentence; so is the preview, the
    // registration and importing again, none of which fetches or writes.
    let events = w.events();
    assert_eq!(
        w.cite(fetched, 1).await,
        Err(WorkbenchError::Invalid(CITE_REVOKED.into()))
    );
    assert_eq!(
        w.import(OWNER, unconfirmed, 1).await,
        Err(WorkbenchError::Invalid(IMPORT_REVOKED.into()))
    );
    assert_eq!(
        w.preview(OWNER, "fake-docs", SCOPED).await.map(|_| ()),
        Err(refused())
    );
    assert_eq!(
        w.register(OWNER, "fake-docs", SCOPED, fetched_expectation())
            .await
            .map(|_| ()),
        Err(refused())
    );
    assert_eq!(w.fetches(), fetches);
    assert_eq!(w.events(), events);

    // Allowing a narrower scope again does not close the mark; the same scope
    // does, and the material is citable again.
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/scoped/sub/")
        .await;
    assert_eq!(w.row(fetched).await, (true, true, false, 1));
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/scoped/").await;
    assert_eq!(w.row(fetched).await, (false, false, false, 1));
    assert_eq!(w.row(unconfirmed).await, (true, false, true, 1));
    w.cite(fetched, 1).await.expect("cited again");
}

#[tokio::test]
async fn a_material_without_a_grant_counts_as_revoked_and_a_contradictory_stream_revokes_all() {
    let w = World::new().await;
    let live = w.grant(w.topic, "fake-docs", ORIGIN, "/").await;
    let before_scopes = w.plant_material(1, None).await;
    let with_grant = w.plant_material(2, Some(live)).await;
    // A grant no stream ever made is not a grant.
    let invented = w.plant_material(3, Some(id(0xFEED))).await;
    assert_eq!(w.row(before_scopes).await, (true, true, false, 1));
    assert_eq!(w.row(with_grant).await, (false, false, false, 1));
    assert_eq!(w.row(invented).await, (true, true, false, 1));
    assert_eq!(
        w.import(OWNER, before_scopes, 1).await,
        Err(WorkbenchError::Invalid(IMPORT_REVOKED.into())),
    );
    assert_eq!(
        w.import(OWNER, with_grant, 1).await,
        Err(WorkbenchError::Invalid(
            "This material's current version is not an unconfirmed import.".into()
        )),
        "the control: a granted fetched material is simply not an unconfirmed import"
    );

    // A contradiction in the scope stream (a revocation of a grant that was
    // never made) fails closed: every online material is revoked, whatever
    // grant it records, and the fetching commands are `Unavailable`.
    w.plant_unknown_revocation().await;
    assert_eq!(w.row(with_grant).await, (true, true, false, 1));
    assert_eq!(
        w.preview(OWNER, "fake-docs", SCOPED).await.map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
}

#[tokio::test]
async fn a_revocation_during_the_fetch_conflicts_a_registration_and_withdraws_a_preview() {
    let w = World::new().await;
    for (name, preview) in [("register", false), ("preview", true)] {
        w.grant(w.topic, "fake-docs", ORIGIN, "/docs/scoped/").await;
        let (store, config, topic, command) =
            (w.store.clone(), w.config.clone(), w.topic, w.command());
        let seed = 7_000_000 + w.command().as_u128() as u64;
        w.during_fetch(move || {
            let (store, config) = (store.clone(), config.clone());
            async move {
                let (ids, clock) = (FakeId::new(seed, seed), FakeClock::new(NOW_MS));
                revoke_connector_scope(
                    &ConnectorScopeCommandPorts {
                        commit: store.as_ref(),
                        reads: store.as_ref(),
                        ledger: store.as_ref(),
                        content: store.as_ref(),
                        ids: &ids,
                        clock: &clock,
                    },
                    &config,
                    &human(OWNER),
                    ConnectorScopeRequest {
                        topic_id: topic,
                        command_id: command,
                        connection: "fake-docs".into(),
                        target: ScopeTarget::Origin(ORIGIN.into()),
                        path_prefix: Some("/docs/scoped/".into()),
                    },
                )
                .await
                .expect("revoke while the fetch is in flight");
            }
        });
        let fetches = w.fetches();
        let events = w.events();
        let outcome = if preview {
            w.preview(OWNER, "fake-docs", SCOPED).await.map(|_| ())
        } else {
            w.register(OWNER, "fake-docs", SCOPED, fetched_expectation())
                .await
                .map(|_| ())
        };
        assert_eq!(
            outcome,
            Err(if preview {
                refused()
            } else {
                WorkbenchError::Conflict
            }),
            "{name}"
        );
        assert_eq!(w.fetches(), fetches + 1, "{name}: it was in flight");
        assert_eq!(w.events(), events + 1, "{name}: only the revocation");
        assert!(w.registered().is_empty(), "{name}");
    }
}

#[tokio::test]
async fn a_grant_added_during_a_preview_is_judged_again_and_keeps_the_document() {
    let w = World::new().await;
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/scoped/").await;
    let (store, config, topic, command) = (w.store.clone(), w.config.clone(), w.topic, w.command());
    w.during_fetch(move || {
        let (store, config) = (store.clone(), config.clone());
        async move {
            let (ids, clock) = (FakeId::new(8_000_000, 8_000_000), FakeClock::new(NOW_MS));
            ideapot_application::grant_connector_scope(
                &ConnectorScopeCommandPorts {
                    commit: store.as_ref(),
                    reads: store.as_ref(),
                    ledger: store.as_ref(),
                    content: store.as_ref(),
                    ids: &ids,
                    clock: &clock,
                },
                &config,
                &human(OWNER),
                ConnectorScopeRequest {
                    topic_id: topic,
                    command_id: command,
                    connection: "fake-docs".into(),
                    target: ScopeTarget::Origin(ORIGIN.into()),
                    path_prefix: Some("/other-docs/".into()),
                },
            )
            .await
            .expect("grant while the fetch is in flight");
        }
    });
    let preview = w.preview(OWNER, "fake-docs", SCOPED).await.unwrap();
    assert!(matches!(preview, OnlineMaterialPreviewWire::Fetched { .. }));
}

#[tokio::test]
async fn a_corrupt_stored_scope_makes_every_fetching_command_unavailable() {
    let w = World::new().await;
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/scoped/").await;
    w.plant_corrupt_scope().await;
    let events = w.events();
    assert_eq!(
        w.preview(OWNER, "fake-docs", SCOPED).await.map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
    assert_eq!(
        w.register(OWNER, "fake-docs", SCOPED, fetched_expectation())
            .await
            .map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
    assert_eq!(
        online_sources(&w.ports(), &human(OWNER), w.topic).await,
        Err(WorkbenchError::Unavailable)
    );
    // The refusal does not depend on the address: an ungranted one is the
    // same `Unavailable`, not the policy sentence.
    assert_eq!(
        w.preview(OWNER, "fake-docs", MISSING).await.map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
    assert_eq!(w.fetches(), 0);
    assert_eq!(w.events(), events);
}

/// The member's source list as `(connection, allowed prefixes)`.
async fn listed(w: &World) -> Vec<(String, Vec<String>)> {
    online_sources(&w.ports(), &human(MEMBER), w.topic)
        .await
        .unwrap()
        .sources
        .into_iter()
        .map(|source| (source.connection, source.allowed_prefixes))
        .collect()
}

/// A ledger that, on the next read of the scope stream, removes the member
/// from the topic first: the world changes while the scope is read again.
struct RemovingLedger {
    store: Arc<MemoryCommitPort>,
    topic: Uuid,
    armed: Arc<AtomicBool>,
}

#[async_trait]
impl LedgerReaderPort for RemovingLedger {
    async fn load_events(&self, stream_id: Uuid) -> Result<Vec<RecordedDomainEvent>, PortError> {
        if stream_id == ideapot_application::connector_scope_stream_id(self.topic)
            && self.armed.swap(false, Ordering::SeqCst)
        {
            handle_membership(
                self.store.as_ref(),
                self.store.clone(),
                &FakeId::new(6_000_000, 6_000_000),
                &FakeClock::new(NOW_MS),
                &human(OWNER),
                MembershipRequest {
                    command_id: id(0xC0DE_6000),
                    topic_id: self.topic,
                    member_id: id(MEMBER),
                    action: MembershipAction::Remove,
                },
            )
            .await
            .expect("remove the member while the scope is read");
        }
        self.store.load_events(stream_id).await
    }
    async fn load_events_from(
        &self,
        stream_id: Uuid,
        after_version: u64,
    ) -> Result<Vec<RecordedDomainEvent>, PortError> {
        self.store.load_events_from(stream_id, after_version).await
    }
    async fn load_events_after_global(
        &self,
        after_cursor: LedgerPosition,
        scope: &EventScope,
    ) -> Result<ReplayBatch, PortError> {
        self.store
            .load_events_after_global(after_cursor, scope)
            .await
    }
}

/// A workbench read that revokes a scope right after it hands out its first
/// snapshot: the revocation commits between the snapshot and the command.
struct RevokingReads {
    store: Arc<MemoryCommitPort>,
    config: ConnectorsConfig,
    topic: Uuid,
    prefix: &'static str,
    armed: AtomicBool,
}

#[async_trait]
impl WorkbenchReadPort for RevokingReads {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        let snapshot = self.store.workbench_snapshot(topic_id).await?;
        if self.armed.swap(false, Ordering::SeqCst) {
            let (ids, clock) = (FakeId::new(9_100_000, 9_100_000), FakeClock::new(NOW_MS));
            revoke_connector_scope(
                &ConnectorScopeCommandPorts {
                    commit: self.store.as_ref(),
                    reads: self.store.as_ref(),
                    ledger: self.store.as_ref(),
                    content: self.store.as_ref(),
                    ids: &ids,
                    clock: &clock,
                },
                &self.config,
                &human(OWNER),
                ConnectorScopeRequest {
                    topic_id: self.topic,
                    command_id: id(0xC0DE_9100),
                    connection: "fake-docs".into(),
                    target: ScopeTarget::Origin(ORIGIN.into()),
                    path_prefix: Some(self.prefix.into()),
                },
            )
            .await
            .expect("revoke between the snapshot and the commit");
        }
        Ok(snapshot)
    }
}

impl World {
    /// Every later fetch first revokes `prefix` of `fake-docs` on the topic.
    fn revoke_during_fetch(&self, prefix: &'static str) {
        let (store, config, topic, command) = (
            self.store.clone(),
            self.config.clone(),
            self.topic,
            self.command(),
        );
        self.during_fetch(move || {
            let (store, config) = (store.clone(), config.clone());
            async move {
                let (ids, clock) = (FakeId::new(7_500_000, 7_500_000), FakeClock::new(NOW_MS));
                revoke_connector_scope(
                    &ConnectorScopeCommandPorts {
                        commit: store.as_ref(),
                        reads: store.as_ref(),
                        ledger: store.as_ref(),
                        content: store.as_ref(),
                        ids: &ids,
                        clock: &clock,
                    },
                    &config,
                    &human(OWNER),
                    ConnectorScopeRequest {
                        topic_id: topic,
                        command_id: command,
                        connection: "fake-docs".into(),
                        target: ScopeTarget::Origin(ORIGIN.into()),
                        path_prefix: Some(prefix.into()),
                    },
                )
                .await
                .expect("revoke while the fetch is in flight");
            }
        });
    }
}

#[tokio::test]
async fn a_preview_that_came_through_a_revoked_grant_is_dropped_though_the_request_is_granted() {
    let w = World::new().await;
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/a/").await;
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/b/").await;
    let requested = "http://connector-fake:8090/docs/a/x.md";
    let landed = "http://connector-fake:8090/docs/b/y.md";
    w.stub.script(requested, page(landed));
    // The control: both grants stand, the redirect is followed and shown.
    let shown = w.preview(OWNER, "fake-docs", requested).await.unwrap();
    assert!(matches!(
        shown,
        OnlineMaterialPreviewWire::Fetched { final_address: Some(ref at), .. } if at == landed
    ));
    // B is revoked while the fetch is in flight: the document came through it.
    w.revoke_during_fetch("/docs/b/");
    let events = w.events();
    assert_eq!(
        w.preview(OWNER, "fake-docs", requested).await.map(|_| ()),
        Err(refused())
    );
    assert_eq!(w.events(), events + 1, "only the revocation");
}

#[tokio::test]
async fn a_member_removed_while_the_scope_is_read_again_gets_no_preview() {
    let w = World::new().await;
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/scoped/").await;
    let armed = Arc::new(AtomicBool::new(false));
    let ledger = RemovingLedger {
        store: w.store.clone(),
        topic: w.topic,
        armed: armed.clone(),
    };
    // The fetch moves the scope stream (so it is read again) and arms the
    // removal for that second read.
    let (store, config, topic, command, flag) = (
        w.store.clone(),
        w.config.clone(),
        w.topic,
        w.command(),
        armed.clone(),
    );
    w.during_fetch(move || {
        let (store, config, flag) = (store.clone(), config.clone(), flag.clone());
        async move {
            let (ids, clock) = (FakeId::new(8_500_000, 8_500_000), FakeClock::new(NOW_MS));
            grant_connector_scope(
                &ConnectorScopeCommandPorts {
                    commit: store.as_ref(),
                    reads: store.as_ref(),
                    ledger: store.as_ref(),
                    content: store.as_ref(),
                    ids: &ids,
                    clock: &clock,
                },
                &config,
                &human(OWNER),
                ConnectorScopeRequest {
                    topic_id: topic,
                    command_id: command,
                    connection: "fake-docs".into(),
                    target: ScopeTarget::Origin(ORIGIN.into()),
                    path_prefix: Some("/other-docs/".into()),
                },
            )
            .await
            .expect("grant while the fetch is in flight");
            flag.store(true, Ordering::SeqCst);
        }
    });
    let ports = ConnectorPorts {
        ledger: &ledger,
        ..w.ports()
    };
    let outcome = preview_online_material(
        &ports,
        &human(MEMBER),
        OnlineMaterialPreviewRequestWire {
            topic_id: w.topic,
            connection: "fake-docs".into(),
            address: SCOPED.into(),
        },
    )
    .await;
    assert_eq!(outcome.map(|_| ()), Err(WorkbenchError::NotFound));
    assert!(
        !armed.load(Ordering::SeqCst),
        "the removal ran in the reload"
    );
}

#[tokio::test]
async fn a_revocation_between_the_snapshot_and_a_new_citation_is_a_conflict() {
    let w = World::new().await;
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/scoped/").await;
    let material = w
        .register(OWNER, "fake-docs", SCOPED, fetched_expectation())
        .await
        .unwrap()
        .material_id;
    let reads = Arc::new(RevokingReads {
        store: w.store.clone(),
        config: w.config.clone(),
        topic: w.topic,
        prefix: "/docs/scoped/",
        armed: AtomicBool::new(true),
    });
    let outcome = handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: w.store.as_ref(),
            reads,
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
                evidence: vec![MaterialCitationWire {
                    material_id: material,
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
    assert_eq!(outcome.map(|_| ()), Err(WorkbenchError::Conflict));
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    assert!(view.claims.is_empty(), "no claim was recorded");
}

#[tokio::test]
async fn import_again_is_refused_when_its_own_grant_is_revoked_though_another_covers_it() {
    let w = World::new().await;
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/").await;
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/scoped/").await;
    let gone = "http://connector-fake:8090/docs/scoped/gone.md";
    let material = w
        .register(OWNER, "fake-docs", gone, OnlineExpectationWire::Unconfirmed)
        .await
        .unwrap()
        .material_id;
    w.stub.script(gone, page(gone));
    // The material's own (narrow) grant goes; the wide one still covers the
    // address, but the material is revoked and nothing is fetched.
    w.revoke(w.topic, "fake-docs", ORIGIN, "/docs/scoped/")
        .await;
    let (events, fetches) = (w.events(), w.fetches());
    assert_eq!(
        w.import(OWNER, material, 1).await,
        Err(WorkbenchError::Invalid(IMPORT_REVOKED.into()))
    );
    assert_eq!((w.events(), w.fetches()), (events, fetches));
    // The wide grant still permits a new registration of the same address.
    w.register(OWNER, "fake-docs", gone, fetched_expectation())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_contradictory_scope_stream_makes_import_again_unavailable_not_revoked() {
    let w = World::new().await;
    w.grant(w.topic, "fake-docs", ORIGIN, "/docs/scoped/").await;
    let gone = "http://connector-fake:8090/docs/scoped/gone.md";
    let material = w
        .register(OWNER, "fake-docs", gone, OnlineExpectationWire::Unconfirmed)
        .await
        .unwrap()
        .material_id;
    w.plant_unknown_revocation().await;
    // The display fails closed (revoked), the command says `Unavailable`.
    assert_eq!(w.row(material).await, (true, true, false, 1));
    let (events, fetches) = (w.events(), w.fetches());
    assert_eq!(
        w.import(OWNER, material, 1).await.map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
    assert_eq!((w.events(), w.fetches()), (events, fetches));
}

#[tokio::test]
async fn a_raw_path_that_hid_a_dot_or_separator_is_not_permitted_even_when_it_normalizes_inside() {
    let config = ConnectorsConfig::parse(CONFIG).unwrap();
    let docs = config.web("fake-docs").unwrap();
    let mut permitted = PermittedWebScopes::none();
    permitted.insert(
        "fake-docs",
        id(1),
        WebScope::new(ORIGIN, Some("/docs/scoped/")).unwrap(),
    );
    let at = |raw: &str| check_address(docs, &format!("{ORIGIN}{raw}")).unwrap();
    assert_eq!(
        permitted.permits("fake-docs", &at("/docs/scoped/a.md")),
        Some(id(1))
    );
    for raw in [
        // Normalizes to /docs/scoped/a.md, which is inside the prefix.
        "/docs/scoped/%2e%2e/scoped/a.md",
        "/docs/scoped/%2E%2E/scoped/a.md",
        "/docs/scoped/%2e/a.md",
        "/docs/scoped/sub%2Fa.md",
        "/docs/scoped/sub%5Ca.md",
        "/docs/scoped/sub%5ca.md",
    ] {
        assert_eq!(permitted.permits("fake-docs", &at(raw)), None, "{raw}");
    }
    // A redirect location is judged on its own raw text the same way.
    let from = at("/docs/scoped/a.md");
    for location in [
        "/docs/scoped/%2e%2e/scoped/b.md",
        "%2E%2E/scoped/b.md",
        "http://connector-fake:8090/docs/scoped/%2Fb.md",
    ] {
        let hop =
            ideapot_application::connectors_config::check_redirect(docs, &from, location).unwrap();
        assert_eq!(permitted.permits("fake-docs", &hop), None, "{location}");
    }
    let hop = ideapot_application::connectors_config::check_redirect(docs, &from, "b.md").unwrap();
    assert_eq!(permitted.permits("fake-docs", &hop), Some(id(1)));
    // A whole-origin grant is wide enough for any spelling.
    let mut whole = PermittedWebScopes::none();
    whole.insert("fake-docs", id(2), WebScope::new(ORIGIN, None).unwrap());
    assert_eq!(whole.permits("fake-docs", &at("/a/%2e%2e/b")), Some(id(2)));
}

#[tokio::test]
async fn a_unicode_prefix_permits_the_encoded_address_the_url_carries() {
    let config = ConnectorsConfig::parse(CONFIG).unwrap();
    let docs = config.web("fake-docs").unwrap();
    let mut permitted = PermittedWebScopes::none();
    permitted.insert(
        "fake-docs",
        id(1),
        WebScope::new(ORIGIN, Some("/자료/")).unwrap(),
    );
    let at = |raw: &str| check_address(docs, &format!("{ORIGIN}{raw}")).unwrap();
    for raw in ["/자료/", "/자료/x.md", "/%EC%9E%90%EB%A3%8C/x.md"] {
        assert_eq!(
            permitted.permits("fake-docs", &at(raw)),
            Some(id(1)),
            "{raw}"
        );
    }
    for raw in [
        "/자료x/a.md",
        "/자료2/",
        "/%EC%9E%90%EB%A3%8C/%2e%2e/x.md",
        "/자/x",
    ] {
        assert_eq!(permitted.permits("fake-docs", &at(raw)), None, "{raw}");
    }
}

#[tokio::test]
async fn an_origin_the_configuration_accepts_can_be_granted_whatever_its_spelling() {
    let w = World::new().await;
    let idn = ConnectorsConfig::parse(
        r#"{ "version": 4, "basis": "fixture", "connections": [
          { "id": "idn-docs", "kind": "web", "label": "IDN docs", "boundary": "public_web",
            "network": "public", "auth": {"scheme": "none"},
            "origins": ["https://bücher.example.test"] } ] }"#,
    )
    .expect("the configuration accepts an IDN origin");
    let request = |origin: &str, command: Uuid| ConnectorScopeRequest {
        topic_id: w.topic,
        command_id: command,
        connection: "idn-docs".into(),
        target: ScopeTarget::Origin(origin.into()),
        path_prefix: Some("/docs/".into()),
    };
    assert_eq!(
        grant_connector_scope(
            &w.scope_ports(),
            &idn,
            &human(OWNER),
            request("https://bücher.example.test", w.command()),
        )
        .await,
        Ok(ideapot_application::ConnectorScopeOutcome::Granted)
    );
    // The same origin spelled as punycode is the same scope.
    assert_eq!(
        grant_connector_scope(
            &w.scope_ports(),
            &idn,
            &human(OWNER),
            request("https://xn--bcher-kva.example.test/", w.command()),
        )
        .await,
        Ok(ideapot_application::ConnectorScopeOutcome::AlreadyGranted)
    );
    let grant = w
        .active_grant(
            w.topic,
            "idn-docs",
            "https://xn--bcher-kva.example.test",
            "/docs/",
        )
        .await;
    assert_ne!(grant, Uuid::nil());
}
