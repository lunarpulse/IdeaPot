// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Tracking a Git document's branch (epic 11, entry 8) against the in-memory
//! ledger and the stub tracking port: what each answer of the host records
//! (counted as events, content writes, receipts, tracking calls and credential
//! reads), that an observation moves nothing the topic derived, that the
//! reviewed commit's state is a recorded fact of its own, and that only an
//! adoption moves the reviewed commit.

use ideapot_wire::MessageCodeWire;
use std::future::Future;
use std::pin::Pin;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::{
    adopt_online_material_version,
    connectors_config::ConnectorsConfig,
    handle_membership, handle_open_topic, handle_workbench, refresh_online_material,
    register_git_document,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        connector_stub::{
            open_admission, seed_git_scope, stub_git_id, Presented, StubConnectorFetch,
        },
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    AccessReadPort, Actor, ActorKind, CommandExecutionGuard, CommitBatch, CommitPort,
    CommitReceipt, ConnectorAdmission, ConnectorIssue, ConnectorKind, ConnectorPorts,
    ConnectorScopeEvent, ConnectorScopeRevoked, ConnectorSource, ConnectorVersion, ContentDigest,
    ContentRef, ContentWrite, DomainEvent, EventHeader, ExpectedStreamVersion, GitDocument,
    GitFetchOutcome, GitReference, GitTrackOutcome, GitTracked, IdempotencyKey, IdempotencyRecord,
    LedgerReaderPort, MaterialUpstreamChanged, MembershipAction, MembershipRequest,
    OpenTopicRequest, PortError, Principal, RecordedDomainEvent, ReviewedAtSource,
    TopicAccessSnapshot, TopicWorkbenchService, Uuid, WorkbenchCommandPorts, WorkbenchError,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_wire::{
    connector::{
        AdoptOnlineVersionRequestWire, GitDocumentRegisterWire, GitExpectationWire, GitRefKindWire,
        RefreshOnlineMaterialRequestWire, RefreshOnlineMaterialWire, RefreshOnlineOutcomeWire,
    },
    workbench::{
        MaterialCitationWire, TopicWorkbenchWire, WorkbenchActionWire, WorkbenchCommandWire,
    },
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
const MEMBER: u128 = 2;
const OUTSIDER: u128 = 99;
const NOW_MS: i64 = 1_700_000_000_000;
const COMMITTED_AT: i64 = 1_699_999_000_000_000;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-git", "kind": "git", "label": "Fake Git host", "network": "private",
    "api_base": "http://git.connector-fake.test:8092/api/v3",
    "repositories": ["team/handbook"],
    "auth": { "scheme": "bearer", "secret_file": "fake-git-token" },
    "allow_http_credentials": true } ] }"#;

const REPO: &str = "team/handbook";
const GUIDE: &str = "docs/guide.md";
const V1: &str = "# Guide\nfirst\n";
const V2: &str = "# Guide\nsecond\n";
const V1_CRLF: &[u8] = b"# Guide\r\nfirst\r\n";

// The fixed sentences, written out here independently of the service.
const LOST_REASON: &str = "The source denied access or no longer has this document.";
const NOT_TRACKED: MessageCodeWire = MessageCodeWire::GitFixedRef;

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

fn document(commit: u64, bytes: &[u8]) -> GitDocument {
    GitDocument {
        commit: stub_git_id(commit),
        blob: stub_git_id(commit + 1000),
        committed_at_micros: COMMITTED_AT + commit as i64,
        bytes: bytes.to_vec(),
    }
}

/// What the host answers to one tracking read.
fn tracked(head: u64, latest: u64, bytes: &[u8], reviewed: ReviewedAtSource) -> GitTrackOutcome {
    GitTrackOutcome::Tracked(GitTracked {
        head: stub_git_id(head),
        latest: document(latest, bytes),
        reviewed,
    })
}

const REACHABLE: ReviewedAtSource = ReviewedAtSource::Reachable;
const GONE: ReviewedAtSource = ReviewedAtSource::Unavailable;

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

/// A read port that revokes the topic's grant right before its second
/// snapshot: what a command reads first is no longer what its last check sees.
struct RevokesOnSecondRead {
    store: Arc<MemoryCommitPort>,
    calls: AtomicUsize,
    topic: Uuid,
    grant: Uuid,
}

#[async_trait]
impl WorkbenchReadPort for RevokesOnSecondRead {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 1 {
            revoke(&self.store, self.topic, self.grant).await;
        }
        self.store.workbench_snapshot(topic_id).await
    }
}

/// What a command wrote or used, counted from the store and the stub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tally {
    events: usize,
    content: usize,
    receipts: usize,
    tracks: usize,
    reads: usize,
}

impl Tally {
    fn plus(
        self,
        events: usize,
        content: usize,
        receipts: usize,
        tracks: usize,
        reads: usize,
    ) -> Self {
        Self {
            events: self.events + events,
            content: self.content + content,
            receipts: self.receipts + receipts,
            tracks: self.tracks + tracks,
            reads: self.reads + reads,
        }
    }
}

struct World {
    store: Arc<MemoryCommitPort>,
    rec: Arc<Recording>,
    stub: Arc<StubConnectorFetch>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    grant: Uuid,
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
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: id(0xC0DE_0000),
                title: "Versions".into(),
                purpose: "Track the handbook".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id;
        let grant = seed_git_scope(
            store.as_ref(),
            store.as_ref(),
            topic,
            "fake-git",
            REPO,
            "/docs/",
        )
        .await;
        let stub = Arc::new(StubConnectorFetch::new(
            ConnectorsConfig::parse(CONFIG).expect("config"),
        ));
        stub.set_secret("fake-git-token", "tok-1");
        let world = Self {
            rec: Arc::new(Recording {
                store: store.clone(),
                batches: Mutex::new(Vec::new()),
            }),
            stub,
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
            tracks: self.stub.git_track_calls().len(),
            reads: self.stub.credential_reads().len(),
        }
    }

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

    /// Registers `GUIDE` on `main` as it is at commit 1 (text `V1`).
    async fn register(&self) -> Uuid {
        self.register_at(GitRefKindWire::Branch, "main", "branch:main")
            .await
    }

    async fn register_at(&self, kind: GitRefKindWire, reference: &str, script: &str) -> Uuid {
        self.stub.script_git(
            REPO,
            GUIDE,
            script,
            GitFetchOutcome::Fetched(document(1, V1.as_bytes())),
        );
        register_git_document(
            &self.ports(),
            &human(OWNER),
            GitDocumentRegisterWire {
                topic_id: self.topic,
                command_id: self.command(),
                connection: "fake-git".into(),
                repository: REPO.into(),
                path: GUIDE.into(),
                ref_kind: kind,
                reference: reference.into(),
                title: "Guide".into(),
                expectation: GitExpectationWire::Fetched {
                    sha256: sha(V1),
                    commit: stub_git_id(1).as_str().to_owned(),
                },
            },
        )
        .await
        .expect("register")
        .material_id
    }

    /// The host's answer to every later tracking read of `GUIDE` on `main`.
    fn host(&self, outcome: GitTrackOutcome) {
        self.stub.script_git_track(REPO, GUIDE, "main", outcome);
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
            RefreshOnlineMaterialRequestWire {
                topic_id: self.topic,
                command_id: command,
                material_id: material,
                expected_version: version,
            },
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

    async fn adopt(
        &self,
        material: Uuid,
        version: u64,
        sha256: &str,
    ) -> Result<ideapot_wire::connector::AdoptOnlineVersionWire, WorkbenchError> {
        adopt_online_material_version(
            &self.ports(),
            &human(OWNER),
            AdoptOnlineVersionRequestWire {
                topic_id: self.topic,
                command_id: self.command(),
                material_id: material,
                expected_version: version,
                sha256: sha256.into(),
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

    async fn view(&self, who: u128) -> TopicWorkbenchWire {
        self.workbench()
            .read(id(who), self.topic)
            .await
            .expect("read")
    }

    async fn cite(&self, material: Uuid) -> Uuid {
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
                        version: 1,
                    }],
                    condition: None,
                    review_result: Some("Checked".into()),
                    scope: None,
                    interprets: Vec::new(),
                },
            },
        )
        .await
        .expect("claim")
        .target_id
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
                    scope_marker: stream.to_string(),
                    key: Uuid::from_u128(0xBEEF_1000 + version as u128),
                },
                request_digest: [0; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("revoke");
}

/// Appends one more observation to the material's stream, as a stored record
/// that a later pass (or a damaged store) could have left.
async fn append_observation(
    store: &MemoryCommitPort,
    event: MaterialUpstreamChanged,
    writes: Vec<ContentWrite>,
) {
    let stream = event.material_id;
    let version = store.load_events(stream).await.unwrap().len() as u64;
    let event = DomainEvent::MaterialUpstreamChanged(event);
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
                    event_id: Uuid::from_u128(0xBEEF_2000 + version as u128),
                    causation_id: stream,
                    correlation_id: stream,
                    actor: human(OWNER).actor,
                    recorded_at: 1,
                    stream_id: stream,
                    payload: ideapot_application::canonicalize(&event),
                },
                event,
            }],
            content_writes: writes,
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(OWNER),
                    command_type: "ObserveFixture".into(),
                    scope_marker: stream.to_string(),
                    key: Uuid::from_u128(0xBEEF_3000 + version as u128),
                },
                request_digest: [0; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("append the observation");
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

fn observations(events: &[DomainEvent]) -> Vec<ideapot_application::MaterialUpstreamChanged> {
    events
        .iter()
        .filter_map(|event| match event {
            DomainEvent::MaterialUpstreamChanged(observed) => Some(observed.clone()),
            _ => None,
        })
        .collect()
}

// ── What a tracking refresh finds ──────────────────────────────────────────

#[tokio::test]
async fn an_unchanged_branch_is_up_to_date_through_one_tracking_read_that_writes_nothing() {
    let w = World::new().await;
    let material = w.register().await;
    w.host(tracked(1, 1, V1.as_bytes(), REACHABLE));
    let base = w.tally();
    assert_eq!(
        w.refresh(material, 1).await.unwrap(),
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 1)
    );
    assert_eq!(w.tally(), base.plus(0, 0, 0, 1, 1));
    let calls = w.stub.git_track_calls();
    let last = calls.last().unwrap();
    // The read is asked about the commit the topic reviewed, on the branch
    // the document was registered on.
    assert_eq!(
        (
            last.repository.as_str(),
            last.path.as_str(),
            last.branch.as_str()
        ),
        (REPO, GUIDE, "main")
    );
    assert_eq!(last.reviewed, stub_git_id(1).as_str());
    // The head is the reviewed commit: the host has nothing to compare.
    let hits = w.stub.git_track_hits();
    assert_eq!(
        (hits.head, hits.history, hits.compare, hits.contents),
        (1, 1, 0, 1)
    );
}

#[tokio::test]
async fn a_commit_that_changed_the_file_is_one_observation_that_moves_nothing_derived() {
    let w = World::new().await;
    let material = w.register().await;
    w.cite(material).await;
    let before = derived(&w, OWNER).await;
    let detail_before = w
        .workbench()
        .material(id(OWNER), w.topic, material, None)
        .await
        .unwrap();

    w.host(tracked(5, 4, V2.as_bytes(), REACHABLE));
    let base = w.tally();
    let answer = w.refresh(material, 1).await.unwrap();
    assert_eq!(
        bare(answer.clone()),
        refreshed(RefreshOnlineOutcomeWire::NewerVersion, true, 1)
    );
    assert!(answer.cursor.is_some());
    assert_eq!(w.tally(), base.plus(1, 2, 1, 1, 1));
    let batch = w.rec.batches.lock().last().unwrap().clone();
    assert_eq!(batch.events.len(), 1);
    assert_eq!(
        batch.expected_versions.len(),
        3,
        "topic, scope and material"
    );
    assert!(batch.expected_versions.iter().any(|expected| {
        expected.stream_id == ideapot_application::connector_scope_stream_id(w.topic)
    }));
    assert!(batch.topic_guard.is_none());
    let events = w.events_since(base.events);
    let [DomainEvent::MaterialUpstreamChanged(observed)] = events.as_slice() else {
        panic!("expected one observation, got {events:?}");
    };
    assert_eq!(observed.material_id, material);
    assert_eq!(observed.compared_version, 1);
    assert_eq!(
        observed.reviewed_at_source,
        Some(ReviewedAtSource::Reachable),
        "every Git observation states the reviewed commit's state"
    );
    let source = &observed.connector;
    assert_eq!(source.kind, ConnectorKind::Git);
    assert_eq!(source.connection, "fake-git");
    assert_eq!(source.grant, Some(w.grant));
    assert_eq!(source.version, Some(ConnectorVersion::GitCommit));
    assert_eq!(source.body_sha256, Some(ContentDigest::of(V2.as_bytes())));
    assert_eq!(w.text(&observed.body), V2);
    // The pin is the commit that changed the path, not the branch head, and
    // the marker is that commit's hex.
    let pin = source
        .git
        .as_ref()
        .and_then(|git| git.pin.as_ref())
        .unwrap();
    assert_eq!(pin.commit, stub_git_id(4));
    assert_eq!(pin.blob, stub_git_id(1004));
    assert_eq!(
        w.text(source.revision.as_ref().unwrap()),
        stub_git_id(4).as_str()
    );
    // The branch name is reused, not written again.
    let registered = w
        .store
        .events()
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::MaterialRegistered(event) => Some(event),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        source.git.as_ref().map(|git| &git.reference),
        registered
            .connector
            .as_ref()
            .and_then(|source| source.git.as_ref())
            .map(|git| &git.reference)
    );
    assert!(matches!(
        source.git.as_ref().unwrap().reference,
        GitReference::Branch(_)
    ));
    assert_eq!(
        source.provider,
        registered.connector.as_ref().unwrap().provider
    );

    // The topic, its claims, their review need and every availability are
    // byte for byte what they were; the registrant reads both versions.
    assert_eq!(derived(&w, OWNER).await, before);
    let view = w.view(OWNER).await;
    let row = view
        .materials
        .iter()
        .find(|row| row.material_id == material)
        .unwrap();
    assert!(!row.excluded);
    assert_eq!(row.version, 1);
    let online = row.online.as_ref().unwrap();
    assert_eq!(online.sha256, Some(sha(V1)));
    assert!(online.can_refresh);
    let newer = online.newer.as_ref().expect("the newer version");
    assert_eq!(newer.sha256, sha(V2));
    assert_eq!(newer.revision, stub_git_id(4).as_str());
    let detail = w
        .workbench()
        .material(id(OWNER), w.topic, material, None)
        .await
        .unwrap();
    assert_eq!(detail.body, detail_before.body);
    assert_eq!(detail.newer_body.as_deref(), Some(V2));

    // The same observation again records nothing, however often.
    for _ in 0..2 {
        let again = w.tally();
        assert_eq!(
            w.refresh(material, 1).await.unwrap(),
            refreshed(RefreshOnlineOutcomeWire::StillNewer, true, 1)
        );
        assert_eq!(w.tally(), again.plus(0, 0, 0, 1, 1));
    }
    // The branch head moving on without touching the file changes nothing.
    w.host(tracked(9, 4, V2.as_bytes(), REACHABLE));
    let again = w.tally();
    assert_eq!(
        w.refresh(material, 1).await.unwrap().outcome,
        RefreshOnlineOutcomeWire::StillNewer
    );
    assert_eq!(w.tally(), again.plus(0, 0, 0, 1, 1));
    assert_eq!(derived(&w, OWNER).await, before);
}

#[tokio::test]
async fn another_files_commit_and_a_line_ending_only_change_are_not_a_change() {
    let w = World::new().await;
    let material = w.register().await;
    // The branch moved on (head 7) but the file's latest commit is still 1.
    w.host(tracked(7, 1, V1.as_bytes(), REACHABLE));
    let base = w.tally();
    assert_eq!(
        w.refresh(material, 1).await.unwrap(),
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 1)
    );
    assert_eq!(w.tally(), base.plus(0, 0, 0, 1, 1));
    assert_eq!(
        w.stub.git_track_hits().compare,
        1,
        "the head is not the reviewed commit"
    );
    // A commit that only changed the line endings has another commit and
    // blob but the same normalized text: the digest decides.
    w.host(tracked(8, 8, V1_CRLF, REACHABLE));
    let base = w.tally();
    assert_eq!(
        w.refresh(material, 1).await.unwrap(),
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 1)
    );
    assert_eq!(w.tally(), base.plus(0, 0, 0, 1, 1));
}

#[tokio::test]
async fn text_that_returns_to_the_version_in_use_closes_the_newer_version() {
    let w = World::new().await;
    let material = w.register().await;
    w.host(tracked(4, 4, V2.as_bytes(), REACHABLE));
    w.refresh(material, 1).await.unwrap();
    w.host(tracked(6, 6, V1.as_bytes(), REACHABLE));
    let base = w.tally();
    let answer = w.refresh(material, 1).await.unwrap();
    assert_eq!(
        bare(answer.clone()),
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 1)
    );
    assert!(answer.cursor.is_some(), "the revert is itself recorded");
    assert_eq!(w.tally(), base.plus(1, 2, 1, 1, 1));
    let view = w.view(OWNER).await;
    assert!(view.materials[0].online.as_ref().unwrap().newer.is_none());
    let base = w.tally();
    assert_eq!(
        w.adopt(material, 1, &sha(V2)).await,
        Err(invalid(MessageCodeWire::OnlineNoNewer))
    );
    assert_eq!(w.tally(), base);
}

// ── The reviewed commit's state ────────────────────────────────────────────

#[tokio::test]
async fn a_force_push_is_recorded_once_and_leaves_the_stored_copy_and_citations_alone() {
    let w = World::new().await;
    let material = w.register().await;
    w.cite(material).await;
    let before = derived(&w, OWNER).await;
    // The branch was rewritten: the reviewed commit is gone, the file's text
    // is the same.
    w.host(tracked(7, 7, V1.as_bytes(), GONE));
    let base = w.tally();
    let answer = w.refresh(material, 1).await.unwrap();
    assert_eq!(
        bare(answer.clone()),
        refreshed(RefreshOnlineOutcomeWire::ReviewedUnavailable, false, 1)
    );
    assert!(answer.cursor.is_some(), "the status is itself recorded");
    assert_eq!(w.tally(), base.plus(1, 2, 1, 1, 1));
    let events = w.events_since(base.events);
    let [DomainEvent::MaterialUpstreamChanged(observed)] = events.as_slice() else {
        panic!("expected one observation, got {events:?}");
    };
    assert_eq!(
        observed.reviewed_at_source,
        Some(ReviewedAtSource::Unavailable)
    );
    assert_eq!(
        observed.connector.body_sha256,
        Some(ContentDigest::of(V1.as_bytes()))
    );
    // Stored copy, version in use, evidence and every availability stay.
    assert_eq!(derived(&w, OWNER).await, before);
    let view = w.view(OWNER).await;
    let row = &view.materials[0];
    assert_eq!(row.version, 1);
    assert!(!row.excluded);
    assert!(row.online.as_ref().unwrap().newer.is_none());
    assert!(row.access_losses.is_empty());
    let detail = w
        .workbench()
        .material(id(OWNER), w.topic, material, None)
        .await
        .unwrap();
    assert_eq!((detail.body.as_str(), detail.newer_body), (V1, None));

    // The same status again records nothing.
    for _ in 0..2 {
        let again = w.tally();
        assert_eq!(
            w.refresh(material, 1).await.unwrap(),
            refreshed(RefreshOnlineOutcomeWire::StillReviewedUnavailable, false, 1)
        );
        assert_eq!(w.tally(), again.plus(0, 0, 0, 1, 1));
    }
    // A host answer that settles nothing is a failed read: the recorded
    // status stays as it is.
    w.host(GitTrackOutcome::Failed(ConnectorIssue::InvalidResponse));
    let again = w.tally();
    assert_eq!(
        w.refresh(material, 1).await.unwrap().outcome,
        RefreshOnlineOutcomeWire::Unchanged
    );
    assert_eq!(w.tally(), again.plus(0, 0, 0, 1, 1));
    // Reachable again is one more observation, then nothing.
    w.host(tracked(7, 7, V1.as_bytes(), REACHABLE));
    let base = w.tally();
    assert_eq!(
        w.refresh(material, 1).await.unwrap().outcome,
        RefreshOnlineOutcomeWire::ReviewedAvailable
    );
    assert_eq!(w.tally(), base.plus(1, 2, 1, 1, 1));
    let events = w.events_since(base.events);
    let [DomainEvent::MaterialUpstreamChanged(observed)] = events.as_slice() else {
        panic!("expected one observation, got {events:?}");
    };
    assert_eq!(
        observed.reviewed_at_source,
        Some(ReviewedAtSource::Reachable)
    );
    let again = w.tally();
    w.refresh(material, 1).await.unwrap();
    assert_eq!(w.tally(), again.plus(0, 0, 0, 1, 1));
    assert_eq!(derived(&w, OWNER).await, before);
}

#[tokio::test]
async fn adopting_moves_the_reviewed_commit_even_while_it_is_gone_from_the_source() {
    let w = World::new().await;
    let material = w.register().await;
    let claim = w.cite(material).await;
    // Force push with a changed text.
    w.host(tracked(7, 6, V2.as_bytes(), GONE));
    let answer = w.refresh(material, 1).await.unwrap();
    // Both facts are reported: the reviewed commit is gone and a newer text
    // is waiting.
    assert_eq!(
        bare(answer),
        refreshed(RefreshOnlineOutcomeWire::ReviewedUnavailable, true, 1)
    );
    let events = observations(&w.events_since(0));
    assert_eq!(
        events.last().unwrap().reviewed_at_source,
        Some(ReviewedAtSource::Unavailable)
    );
    let base = w.tally();
    let adopted = w.adopt(material, 1, &sha(V2)).await.unwrap();
    assert_eq!(adopted.version, 2);
    // Nothing is fetched or authenticated; body, reason and marker are the
    // three content writes.
    assert_eq!(w.tally().tracks, base.tracks);
    assert_eq!(w.tally().reads, base.reads);
    assert_eq!(w.tally().content, base.content + 3);
    assert_eq!(w.tally().receipts, base.receipts + 1);
    let revised = w
        .events_since(base.events)
        .into_iter()
        .find_map(|event| match event {
            DomainEvent::MaterialRevised(revised) => Some(revised),
            _ => None,
        })
        .expect("the revision");
    let connector = revised.connector.as_ref().unwrap();
    let pin = connector
        .git
        .as_ref()
        .and_then(|git| git.pin.as_ref())
        .unwrap();
    assert_eq!(pin.commit, stub_git_id(6));
    assert_eq!(
        w.text(connector.revision.as_ref().unwrap()),
        stub_git_id(6).as_str()
    );
    assert_eq!(w.text(&revised.body), V2);
    let view = w.view(OWNER).await;
    let own = view.claims.iter().find(|c| c.claim_id == claim).unwrap();
    assert_eq!(own.private_material_revisions.len(), 1);

    // The next refresh asks about the adopted commit and finds it reachable:
    // the adoption closed the unavailable state, so there is nothing to record.
    w.host(tracked(7, 6, V2.as_bytes(), REACHABLE));
    let base = w.tally();
    assert_eq!(
        w.refresh(material, 2).await.unwrap(),
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 2)
    );
    assert_eq!(w.tally(), base.plus(0, 0, 0, 1, 1));
    assert_eq!(
        w.stub.git_track_calls().last().unwrap().reviewed,
        stub_git_id(6).as_str()
    );
}

// ── Losing and regaining the document ──────────────────────────────────────

#[tokio::test]
async fn a_missing_path_branch_or_denied_repository_is_the_registrants_loss_and_success_restores() {
    for issue in [ConnectorIssue::NotFound, ConnectorIssue::AccessDenied] {
        let w = World::new().await;
        let material = w.register().await;
        w.cite(material).await;
        w.host(GitTrackOutcome::Failed(issue));
        let base = w.tally();
        let answer = w.refresh(material, 1).await.unwrap();
        assert_eq!(
            bare(answer.clone()),
            refreshed(RefreshOnlineOutcomeWire::AccessLost, false, 1)
        );
        assert!(answer.cursor.is_some());
        assert_eq!(w.tally().events, base.events + 1);
        assert_eq!(w.tally().receipts, base.receipts + 1);
        let events = w.events_since(base.events);
        let Some(DomainEvent::MaterialAccessLost(lost)) = events.first() else {
            panic!("expected the loss first, got {events:?}");
        };
        assert_eq!(w.text(&lost.reason), LOST_REASON);
        let view = w.view(OWNER).await;
        assert!(
            view.materials[0].excluded,
            "an unavailable material is out of evidence"
        );
        assert!(view.materials[0].online.as_ref().unwrap().can_refresh);

        // A second loss is nothing.
        let again = w.tally();
        assert_eq!(
            w.refresh(material, 1).await.unwrap(),
            refreshed(RefreshOnlineOutcomeWire::StillUnavailable, false, 1)
        );
        assert_eq!(w.tally().events, again.events);
        assert_eq!(w.tally().receipts, again.receipts);

        // The document is back at the same text: the loss closes, nothing more.
        w.host(tracked(1, 1, V1.as_bytes(), REACHABLE));
        let base = w.tally();
        let answer = w.refresh(material, 1).await.unwrap();
        assert_eq!(
            bare(answer.clone()),
            refreshed(RefreshOnlineOutcomeWire::AccessRestored, false, 1)
        );
        assert_eq!(w.tally(), base.plus(1, 0, 1, 1, 1));
        assert!(matches!(
            w.events_since(base.events).as_slice(),
            [DomainEvent::MaterialAccessRestored(e)] if e.restored_by == id(OWNER)
        ));
        assert!(!w.view(OWNER).await.materials[0].excluded);

        // Lost again and found changed: restoration then observation, one commit.
        w.host(GitTrackOutcome::Failed(issue));
        w.refresh(material, 1).await.unwrap();
        w.host(tracked(5, 5, V2.as_bytes(), REACHABLE));
        let base = w.tally();
        assert_eq!(
            bare(w.refresh(material, 1).await.unwrap()),
            refreshed(RefreshOnlineOutcomeWire::AccessRestored, true, 1)
        );
        assert_eq!(w.tally(), base.plus(2, 2, 1, 1, 1));
        assert!(matches!(
            w.events_since(base.events).as_slice(),
            [
                DomainEvent::MaterialAccessRestored(_),
                DomainEvent::MaterialUpstreamChanged(_)
            ]
        ));
    }
}

#[tokio::test]
async fn a_tag_or_commit_registration_is_refused_before_any_work() {
    let w = World::new().await;
    let tag = w.register_at(GitRefKindWire::Tag, "v1", "tag:v1").await;
    let pinned = w
        .register_at(
            GitRefKindWire::Commit,
            stub_git_id(1).as_str(),
            &format!("commit:{}", stub_git_id(1).as_str()),
        )
        .await;
    let view = w.view(OWNER).await;
    for row in &view.materials {
        assert!(
            !row.online.as_ref().unwrap().can_refresh,
            "pinned to a fixed revision"
        );
    }
    w.host(tracked(2, 2, V2.as_bytes(), REACHABLE));
    let base = w.tally();
    for material in [tag, pinned] {
        assert_eq!(w.refresh(material, 1).await, Err(invalid(NOT_TRACKED)));
        assert_eq!(
            w.adopt(material, 1, &sha(V2)).await,
            Err(invalid(MessageCodeWire::OnlineNoNewer))
        );
    }
    assert_eq!(
        w.tally(),
        base,
        "no event, content, receipt, tracking read or credential read"
    );
}

// ── What changes nothing ───────────────────────────────────────────────────

#[tokio::test]
async fn failures_that_say_nothing_about_the_document_change_nothing() {
    let w = World::new().await;
    let material = w.register().await;
    for issue in [
        ConnectorIssue::TimedOut,
        ConnectorIssue::ProviderError,
        ConnectorIssue::RateLimited,
        ConnectorIssue::NotAFile,
        ConnectorIssue::LfsPointer,
        ConnectorIssue::TooLarge,
        ConnectorIssue::InvalidResponse,
    ] {
        w.host(GitTrackOutcome::Failed(issue));
        let base = w.tally();
        let answer = w.refresh(material, 1).await.unwrap();
        assert_eq!(
            answer,
            RefreshOnlineMaterialWire {
                reason: Some(issue.describe().into()),
                ..refreshed(RefreshOnlineOutcomeWire::Unchanged, false, 1)
            }
        );
        assert_eq!(w.tally(), base.plus(0, 0, 0, 1, 1), "{issue:?}");
    }
    // No usable credential: no request is sent.
    w.stub.remove_secret("fake-git-token");
    let base = w.tally();
    let answer = w.refresh(material, 1).await.unwrap();
    assert_eq!(
        answer.reason.as_deref(),
        Some(ConnectorIssue::CredentialsMissing.describe())
    );
    assert_eq!(w.tally(), base.plus(0, 0, 0, 0, 1));
}

#[tokio::test]
async fn a_rotated_token_is_tried_once_and_an_echoing_host_sends_no_document() {
    // A denied token is read once more; the operator's new value is tried.
    let w = World::new().await;
    let material = w.register().await;
    w.host(tracked(4, 4, V2.as_bytes(), REACHABLE));
    w.stub.accept_only(&["tok-2"]);
    let stub = w.stub.clone();
    w.stub.on_fetch(Box::new(move || {
        let stub = stub.clone();
        Box::pin(async move { stub.set_secret("fake-git-token", "tok-2") })
    }));
    let before = w.stub.presented().len();
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::NewerVersion, true, 1)
    );
    assert_eq!(
        w.stub.presented()[before..],
        [
            (Presented::Rejected, Some("tok-1".to_owned())),
            (Presented::Accepted, Some("tok-2".to_owned()))
        ]
    );
    let forbidden = w.stub.git_forbidden();
    assert_eq!(
        forbidden[forbidden.len() - 2..],
        [
            vec!["tok-1".to_owned()],
            vec!["tok-1".to_owned(), "tok-2".to_owned()]
        ]
    );

    // A denial that survives the retry is the registrant's loss.
    let w = World::new().await;
    let material = w.register().await;
    w.host(tracked(4, 4, V2.as_bytes(), REACHABLE));
    w.stub.accept_only(&["other"]);
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()).outcome,
        RefreshOnlineOutcomeWire::AccessLost
    );

    // A host that echoes the credential back sends no document.
    let w = World::new().await;
    let material = w.register().await;
    w.host(tracked(4, 4, V2.as_bytes(), REACHABLE));
    w.stub.echo_secret(true);
    let base = w.tally();
    let answer = w.refresh(material, 1).await.unwrap();
    assert_eq!(
        answer,
        RefreshOnlineMaterialWire {
            reason: Some(ConnectorIssue::InvalidResponse.describe().into()),
            ..refreshed(RefreshOnlineOutcomeWire::Unchanged, false, 1)
        }
    );
    assert!(!answer.reason.unwrap().contains("tok-1"));
    assert_eq!(w.tally(), base.plus(0, 0, 0, 1, 1));
}

#[tokio::test]
async fn an_observation_whose_marker_is_not_its_pinned_commit_is_unavailable() {
    let w = World::new().await;
    let material = w.register().await;
    w.host(tracked(5, 4, V2.as_bytes(), REACHABLE));
    w.refresh(material, 1).await.unwrap();
    let observed = observations(&w.events_since(0)).pop().expect("observation");
    assert_eq!(w.view(OWNER).await.materials[0].version, 1);

    // The same observation, its marker another valid commit's hex.
    let marker = ContentRef {
        content_id: id(0xFEED),
        version: 1,
    };
    let other = stub_git_id(9);
    assert_ne!(other, stub_git_id(4));
    let forged = MaterialUpstreamChanged {
        connector: ConnectorSource {
            revision: Some(marker.clone()),
            ..observed.connector.clone()
        },
        ..observed
    };
    append_observation(
        &w.store,
        forged,
        vec![ContentWrite {
            reference: marker,
            body: other.as_str().to_owned(),
        }],
    )
    .await;
    assert_eq!(
        w.workbench().read(id(OWNER), w.topic).await.map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
    let base = w.tally();
    assert_eq!(
        w.adopt(material, 1, &sha(V2)).await,
        Err(WorkbenchError::Unavailable)
    );
    assert_eq!(w.tally().receipts, base.receipts);
}

#[tokio::test]
async fn an_inconclusive_pass_restores_nothing_while_access_is_lost() {
    let w = World::new().await;
    let material = w.register().await;
    w.host(GitTrackOutcome::Failed(ConnectorIssue::NotFound));
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()).outcome,
        RefreshOnlineOutcomeWire::AccessLost
    );
    // The text changed, but the host failed the compare: that neither
    // restores the loss nor records the text.
    let outcomes = [
        GitTrackOutcome::Failed(ConnectorIssue::ProviderError),
        GitTrackOutcome::Failed(ConnectorIssue::InvalidResponse),
    ];
    for outcome in outcomes {
        w.host(outcome);
        let base = w.tally();
        let answer = w.refresh(material, 1).await.unwrap();
        assert_eq!(answer.outcome, RefreshOnlineOutcomeWire::Unchanged);
        assert_eq!(w.tally(), base.plus(0, 0, 0, 1, 1));
    }
    assert!(w.view(OWNER).await.materials[0].excluded);
    // A settled pass restores and records together.
    w.host(tracked(5, 5, V2.as_bytes(), REACHABLE));
    let base = w.tally();
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()).outcome,
        RefreshOnlineOutcomeWire::AccessRestored
    );
    assert!(matches!(
        w.events_since(base.events).as_slice(),
        [
            DomainEvent::MaterialAccessRestored(_),
            DomainEvent::MaterialUpstreamChanged(_)
        ]
    ));
}

#[tokio::test]
async fn a_credential_that_is_the_reviewed_commit_is_refused_before_any_track_request() {
    let w = World::new().await;
    let material = w.register().await;
    w.host(tracked(4, 4, V2.as_bytes(), REACHABLE));
    // The stored reviewed commit goes into the compare address: a credential
    // equal to it must never be sent in one.
    w.stub.set_secret("fake-git-token", stub_git_id(1).as_str());
    let base = w.tally();
    assert_eq!(
        w.refresh(material, 1).await,
        Err(invalid(MessageCodeWire::GitNotAllowed))
    );
    assert_eq!(w.tally().tracks, base.tracks, "no tracking read");
    assert_eq!(w.stub.git_track_hits().compare, 0);
    assert_eq!(w.tally().events, base.events);
}

#[tokio::test]
async fn a_connection_gone_from_the_configuration_is_answered_only_while_the_scope_stands() {
    let w = World::new().await;
    let material = w.register().await;
    let without = Arc::new(StubConnectorFetch::new(
        ConnectorsConfig::parse(r#"{ "version": 4, "basis": "fixture", "connections": [] }"#)
            .expect("config"),
    ));
    let reads = RevokesOnSecondRead {
        store: w.store.clone(),
        calls: AtomicUsize::new(0),
        topic: w.topic,
        grant: w.grant,
    };
    let ports = ConnectorPorts {
        reads: &reads,
        fetch: without.as_ref(),
        ..w.ports()
    };
    // The grant moves while the command runs: the answer would describe a
    // state it can no longer see.
    let base = w.tally();
    assert_eq!(
        refresh_online_material(
            &ports,
            &human(OWNER),
            RefreshOnlineMaterialRequestWire {
                topic_id: w.topic,
                command_id: w.command(),
                material_id: material,
                expected_version: 1,
            }
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    // Only the revocation was written, and it did not go through the refresh.
    assert_eq!(w.tally().events, base.events + 1);
    assert_eq!(w.tally().receipts, base.receipts);

    // Nothing moving: the same absence is the plain eventless answer.
    let w = World::new().await;
    let material = w.register().await;
    let ports = ConnectorPorts {
        fetch: without.as_ref(),
        ..w.ports()
    };
    let base = w.tally();
    assert_eq!(
        refresh_online_material(
            &ports,
            &human(OWNER),
            RefreshOnlineMaterialRequestWire {
                topic_id: w.topic,
                command_id: w.command(),
                material_id: material,
                expected_version: 1,
            }
        )
        .await,
        Ok(RefreshOnlineMaterialWire {
            reason: Some(ConnectorIssue::ConnectionNotConfigured.describe().into()),
            ..refreshed(RefreshOnlineOutcomeWire::Unchanged, false, 1)
        })
    );
    assert_eq!(w.tally(), base);
}

// ── Authorization, scope and races ─────────────────────────────────────────

#[tokio::test]
async fn only_the_registrant_refreshes_and_a_replay_is_served_after_authorization() {
    let w = World::new().await;
    let material = w.register().await;
    w.host(tracked(4, 4, V2.as_bytes(), REACHABLE));
    let base = w.tally();
    assert_eq!(
        w.refresh_as(MEMBER, w.command(), material, 1).await,
        Err(invalid(MessageCodeWire::OnlineMaterialUnavailable))
    );
    assert_eq!(
        w.refresh_as(OUTSIDER, w.command(), material, 1).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        w.tally(),
        base,
        "no tracking read, credential read or write"
    );

    let command = w.command();
    let first = w.refresh_as(OWNER, command, material, 1).await.unwrap();
    let settled = w.tally();
    assert_eq!(settled, base.plus(1, 2, 1, 1, 1));
    // The lost response: the same command answers again with no read.
    assert_eq!(
        w.refresh_as(OWNER, command, material, 1).await,
        Ok(first.clone())
    );
    assert_eq!(w.tally(), settled);
    // A replay is served only to a current member.
    assert_eq!(
        w.refresh_as(OUTSIDER, command, material, 1).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.tally(), settled);
}

#[tokio::test]
async fn a_revoked_scope_stops_the_refresh_before_any_read_and_a_revoke_during_it_conflicts() {
    let w = World::new().await;
    let material = w.register().await;
    w.host(tracked(4, 4, V2.as_bytes(), REACHABLE));
    // A grant revoked while the host is read: the commit expects the scope
    // stream where it was, so nothing is written.
    let store = w.store.clone();
    let topic = w.topic;
    let grant = w.grant;
    let hooked = Arc::new(AtomicUsize::new(0));
    w.stub.on_fetch(Box::new(move || {
        let store = store.clone();
        let first = hooked.fetch_add(1, Ordering::SeqCst) == 0;
        Box::pin(async move {
            if first {
                revoke(&store, topic, grant).await;
            }
        }) as Pin<Box<dyn Future<Output = ()> + Send>>
    }));
    let base = w.tally();
    assert_eq!(w.refresh(material, 1).await, Err(WorkbenchError::Conflict));
    // The only event and receipt are the revocation's own, recorded by the hook.
    assert_eq!(w.tally().events, base.events + 1);
    assert_eq!(w.tally().receipts, base.receipts + 1);
    // Afterwards the scope is simply gone: no read at all.
    let base = w.tally();
    assert_eq!(
        w.refresh(material, 1).await,
        Err(invalid(MessageCodeWire::OnlineScopeRevoked))
    );
    assert_eq!(w.tally(), base);
    let view = w.view(OWNER).await;
    let online = view.materials[0].online.as_ref().unwrap();
    assert!(online.scope_revoked && !online.can_refresh);
}
